//! Ender and Flux Alternators, which the crafters look for around them.
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockKey,
    BlockPart, BlockState, ClientHost, Direction, ENERGY, Host, HostTransaction, LevelHost,
    LevelRef, ModContainer, ModEnergyBuffer, ParticleKey, ParticleOptions, Registrar, Screen,
    ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, StateForPlacementEvent,
};

use crate::nbt;
use crate::{gui, rules};

const FLUX: &str = "flux_alternator";
pub const CAPACITY: i32 = 80_000;
/// How far a crafter reaches, in blocks each way.
const REACH: i32 = 3;
/// Ticks between two looks around.
const LOOK_EVERY: i64 = 10;
const SIZE: [f32; 2] = [176.0, 194.0];
pub const BAR: [f32; 2] = [7.0, 17.0];

pub fn register(r: &mut dyn Registrar) {
    for name in ["ender_alternator", FLUX] {
        let block = r.block_key(&crate::id(name));
        r.block_part(block, Facing);
    }
    let block = r.block_key(&crate::id(FLUX));
    let kind = r.block_entity_type(FLUX).blocks(&[FLUX]).build();
    r.block_entity_part(&kind, Flux)
        .expect("the flux alternator is this mod's block entity type");
    r.block_container(&block, no_items(FLUX));
    let buffer = ModEnergyBuffer {
        extract_faces: [true; 6],
        max_extract: CAPACITY,
        ..buffer(CAPACITY)
    };
    r.block_energy(&block, buffer);
}

/// A menu without items: its one slot is hidden and takes nothing.
pub fn no_items(menu: &str) -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![]),
        inputs: vec![],
        outputs: vec![],
        menu: Some(crate::id(menu)),
    }
}

/// An energy buffer cables fill from every side.
pub fn buffer(capacity: i32) -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity,
        max_insert: capacity,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// Points away from the block it was placed on.
struct Facing;

#[mod_api::horizon_part]
impl BlockPart for Facing {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = name(event.context.face);
        let state = level.state_with_property(event.state, "facing", facing)?;
        Some(Some(state))
    }
}

fn name(way: Direction) -> &'static str {
    match way {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// The block a facing points at, and where on this block its particles start.
fn ahead(facing: &str) -> ([i32; 3], [f64; 3]) {
    match facing {
        "down" => ([0, -1, 0], [0.5, -0.25, 0.5]),
        "north" => ([0, 0, -1], [0.5, 0.5, 0.0]),
        "south" => ([0, 0, 1], [0.5, 0.5, 1.0]),
        "west" => ([-1, 0, 0], [0.0, 0.5, 0.5]),
        "east" => ([1, 0, 0], [1.0, 0.5, 0.5]),
        _ => ([0, 1, 0], [0.5, 1.0, 0.5]),
    }
}

type Around = (i64, Vec<[i32; 3]>);
type Seen = HashMap<(String, [i32; 3]), Around>;
/// Where each crafter last saw alternators, and when.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

pub fn clear() {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The alternators `wanted` around a crafter.
pub fn around(host: &dyn Host, level: LevelRef, pos: [i32; 3], wanted: BlockKey) -> Vec<[i32; 3]> {
    let now = level.game_time(host).unwrap_or(0);
    let place = (host.dimension().to_string(), pos);
    let seen = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|seen| seen.get(&place).cloned());
    let still = |at: &[i32; 3]| level.block(host, *at) == Some(wanted);
    if let Some((when, found)) = seen
        && (0..LOOK_EVERY).contains(&(now - when))
    {
        return found.into_iter().filter(still).collect();
    }
    let cells = -REACH..=REACH;
    let mut found = Vec::new();
    for z in cells.clone() {
        for y in cells.clone() {
            for x in cells.clone() {
                let at = [pos[0] + x, pos[1] + y, pos[2] + z];
                if still(&at) {
                    found.push(at);
                }
            }
        }
    }
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    seen.get_or_insert_default()
        .insert(place, (now, found.clone()));
    found
}

/// The alternators of `at` that hold at least `rate` FE.
pub fn charged(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Vec<[i32; 3]>,
    rate: i32,
) -> Vec<[i32; 3]> {
    let rate = rate.unsigned_abs();
    at.into_iter()
        .filter(|&at| {
            let energy = level.capability(host, &ENERGY, at, Some(Direction::Up));
            energy.is_some_and(|energy| energy.amount(host) >= rate)
        })
        .collect()
}

pub fn drain(host: &mut dyn ServerHost, level: LevelRef, at: &[[i32; 3]], rate: i32) {
    let _ = host.transaction(|host, tx| {
        for &at in at {
            if let Some(energy) = level.capability(host, &ENERGY, at, Some(Direction::Up)) {
                energy.extract(host, tx, rate.unsigned_abs());
            }
        }
        Ok::<_, ()>(())
    });
}

/// Portal particles from every alternator with nothing in front of it.
pub fn sparkle(host: &mut dyn ServerHost, level: LevelRef, at: &[[i32; 3]], portal: ParticleKey) {
    for &at in at {
        let facing = level.block_property(host, at, "facing").unwrap_or_default();
        let (step, start) = ahead(&facing);
        let front: [i32; 3] = std::array::from_fn(|axis| at[axis] + step[axis]);
        let open = level
            .block(host, front)
            .is_some_and(|block| block.id(host).ends_with(":air"));
        if open {
            let from = std::array::from_fn(|axis| f64::from(at[axis]) + start[axis]);
            let portal = ParticleOptions::simple(portal);
            level.send_particles(host, &portal, None, from, [0.0; 3], 0.1, 1);
        }
    }
}

struct Flux;

#[mod_api::horizon_part]
impl BlockPart for Flux {}

#[mod_api::horizon_part]
impl BlockEntityPart for Flux {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let data = rules::split(nbt::int(&event.entity.nbt, "energy")).to_vec();
        if event.entity.data != data {
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            slots: vec![None],
            inventory_x: 8.0,
            inventory_y: 112.0,
            own_labels: true,
            own_background: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let (origin, energy) = (event.origin, rules::join(event.data, 0));
        gui::background(host, event.draw, origin, FLUX, SIZE, (FLUX, None), 8.0);
        gui::energy(event.draw, origin, BAR, energy, CAPACITY);
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let energy = rules::join(event.data, 0);
        let line = gui::energy_line(event.at, BAR, energy, CAPACITY);
        event.lines.extend(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_points_somewhere_else() {
        let ways = ["down", "up", "north", "south", "west", "east"];
        let mut steps: Vec<_> = ways.map(|way| ahead(way).0).into();
        steps.sort_unstable();
        steps.dedup();
        assert_eq!(steps.len(), 6);
        for way in ways {
            let (step, start) = ahead(way);
            let axis = step.iter().position(|&side| side != 0).unwrap();
            // The particles start on the side it points to.
            assert_eq!(start[axis] > 0.5, step[axis] > 0);
        }
    }
}
