//! The Quantum Compressor: packs a great many of one material into one item, with power.
use std::sync::Arc;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState, CanPlaceItemEvent,
    ClientHost, Host, ItemStack, LevelHost, MenuButtonEvent, ModContainer, Registrar, Screen,
    ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
    StateForPlacementEvent,
};

use crate::gui::{self, button};
use crate::inventory::{combines, most, put};
use crate::nbt::{self, Compound, Tag, field, int, int_or, list, set};
use crate::panel::{self, Panel};
use crate::recipes::{Compression, Side, book};
use crate::{alternator, config, display, rules};

const NAME: &str = "compressor";
const CAPACITY: i32 = 10_000_000;
const OUT: usize = 0;
const IN: usize = 1;
const CATALYST: usize = 2;
/// The most different items of one material it holds.
const MOST_VARIANTS: usize = 100;

const ENERGY: &str = "energy";
const PROGRESS: &str = "Progress";
const INPUTS: &str = "Inputs";
const EJECTING: &str = "Ejecting";
const LIMITED: &str = "Limited";
/// For clients: the material inside, and what it becomes.
const MATERIAL: &str = "Material";
const PREVIEW: &str = "Preview";

const SIZE: [f32; 2] = [176.0, 194.0];
const SLOTS: [[f32; 2]; 3] = [[135.0, 48.0], [65.0, 48.0], [38.0, 48.0]];
const EJECT: [f32; 2] = [69.0, 30.0];
const LIMIT: [f32; 2] = [91.0, 74.0];
const BAR: [f32; 2] = [60.0, 74.0];
const ARROW: [f32; 2] = [96.0, 47.0];

/// Where each number is in the menu's data slots.
mod data {
    pub const ENERGY: usize = 0;
    pub const PROGRESS: usize = 2;
    pub const POWER: usize = 4;
    pub const COUNT: usize = 6;
    pub const REQUIRED: usize = 8;
    pub const EJECTING: usize = 10;
    pub const LIMITED: usize = 11;
}

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(&crate::id(NAME));
    let kind = r.block_entity_type(NAME).blocks(&[NAME]).build();
    r.block_part(block, Facing);
    r.block_entity_part(&kind, Compressor)
        .expect("the compressor is this mod's block entity type");
    r.block_container(
        &block,
        ModContainer {
            slots: 3,
            faces: std::array::from_fn(|_| vec![OUT, IN]),
            inputs: vec![IN],
            outputs: vec![OUT],
            menu: Some(crate::id(NAME)),
        },
    );
    r.block_energy(&block, alternator::buffer(CAPACITY));
}

/// Faces the player who places it.
struct Facing;

#[mod_api::horizon_part]
impl BlockPart for Facing {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = toward(event.context.yaw);
        let state = level.state_with_property(event.state, "facing", facing)?;
        Some(Some(state))
    }
}

/// The side that faces a player looking along `yaw`.
fn toward(yaw: f32) -> &'static str {
    // Yaw 0 looks south, and grows clockwise.
    const SIDES: [&str; 4] = ["north", "east", "south", "west"];
    SIDES[(yaw / 90.0).round().rem_euclid(4.0) as usize % 4]
}

type Inputs = Vec<(ItemStack, i32)>;

/// What is inside: one of each item, and how many.
fn inputs(host: &dyn Host, saved: &Compound) -> Inputs {
    let entries = list(saved, INPUTS).iter().filter_map(|entry| match entry {
        Tag::Compound(entry) => Some((
            nbt::load(host, field(entry, "Item"))?,
            int(entry, "Count").max(0),
        )),
        _ => None,
    });
    entries.collect()
}

fn keep_inputs(host: &dyn Host, saved: &mut Compound, inputs: &Inputs) {
    let entries = inputs.iter().map(|(stack, count)| {
        Tag::Compound(Compound::from([
            ("Item".into(), nbt::save(host, Some(stack))),
            ("Count".into(), Tag::Int(*count)),
        ]))
    });
    let entries = entries.collect();
    saved.insert(INPUTS.into(), Tag::List(entries));
}

fn total(inputs: &Inputs) -> i32 {
    inputs
        .iter()
        .fold(0, |sum, (_, count)| sum.saturating_add(*count))
}

struct Compressor;

impl Compressor {
    fn recipe(
        host: &dyn Host,
        material: Option<&ItemStack>,
        catalyst: Option<&ItemStack>,
    ) -> Option<Arc<Compression>> {
        let (material, catalyst) = (material?, catalyst?);
        let book = book(host, Side::Server);
        let mut fitting = book.compressions.iter();
        let found = fitting.find(|recipe| {
            recipe.need.takes(host, material) && recipe.catalyst.takes(host, catalyst)
        });
        found.cloned()
    }

    /// Takes the material in the slot in. Whether it took any.
    fn absorb(
        host: &dyn Host,
        slot: &mut Option<ItemStack>,
        inputs: &mut Inputs,
        recipe: &Compression,
        limited: bool,
    ) -> bool {
        let Some(stack) = slot.as_ref() else {
            return false;
        };
        let count = total(inputs);
        let room = if limited {
            recipe.count.saturating_sub(count)
        } else {
            i32::MAX - count
        };
        let taken = u32::try_from(room).unwrap_or(0).min(stack.count());
        let known = inputs
            .iter()
            .position(|(other, _)| other.is_stackable_with(stack));
        let fits =
            known.is_some() || inputs.len() < MOST_VARIANTS && recipe.need.takes(host, stack);
        if taken == 0 || !fits {
            return false;
        }
        let Some(stack) = slot.take() else {
            return false;
        };
        let one = stack.clone().split(1).taken;
        *slot = stack.split(taken).remainder;
        match (known, one) {
            (Some(at), _) => inputs[at].1 += taken as i32,
            (None, Some(one)) => inputs.push((one, taken as i32)),
            (None, None) => {}
        }
        true
    }

    /// Puts what went in last into the output slot, as much as fits.
    fn eject(host: &dyn Host, out: &mut Option<ItemStack>, inputs: &mut Inputs) -> bool {
        let Some((stack, count)) = inputs.last_mut() else {
            return false;
        };
        let there = match out.as_ref() {
            Some(other) if !other.is_stackable_with(stack) => return false,
            Some(other) => other.count(),
            None => 0,
        };
        let room = most(host, stack).saturating_sub(there);
        let moved = u32::try_from(*count).unwrap_or(0).min(room);
        if moved > 0 {
            let mut more = stack.clone();
            if more.set_count(moved).is_err() {
                return false;
            }
            put(out, more);
        }
        *count -= moved as i32;
        if *count <= 0 {
            inputs.pop();
        }
        moved > 0
    }

    fn panel(count: usize) -> Panel<'static> {
        Panel {
            screen: NAME,
            size: SIZE,
            count,
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Compressor {}

#[mod_api::horizon_part]
impl BlockEntityPart for Compressor {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot as usize != OUT)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let mut items = event.entity.items.clone();
        let mut saved = event.entity.nbt.clone();
        let mut inside = inputs(host, &saved);
        let (mut changed, mut moved) = (false, false);
        let limited = int_or(&saved, LIMITED, 1) != 0;
        let material = inside.first().map(|(stack, _)| stack.clone());
        let material = material.or_else(|| items[IN].clone());
        let recipe = Self::recipe(host, material.as_ref(), items[CATALYST].as_ref());

        if int(&saved, EJECTING) != 0 {
            moved = Self::eject(host, &mut items[OUT], &mut inside);
            if inside.is_empty() {
                set(&mut saved, EJECTING, 0);
                changed = true;
            }
            if int(&saved, PROGRESS) != 0 {
                set(&mut saved, PROGRESS, 0);
                changed = true;
            }
        } else if let Some(recipe) = &recipe {
            moved = Self::absorb(host, &mut items[IN], &mut inside, recipe, limited);
            let energy = int(&saved, ENERGY);
            let progress = int(&saved, PROGRESS);
            if total(&inside) >= recipe.count {
                let step = recipe.rate.min(recipe.power - progress).min(energy).max(0);
                let progress = progress + step;
                if step > 0 {
                    set(&mut saved, ENERGY, energy - step);
                    set(&mut saved, PROGRESS, progress);
                    changed = true;
                }
                if progress >= recipe.power && combines(host, items[OUT].as_ref(), &recipe.result) {
                    put(&mut items[OUT], recipe.result.clone());
                    rules::consume(&mut inside, recipe.count);
                    set(&mut saved, PROGRESS, 0);
                    moved = true;
                }
            }
        } else if int(&saved, PROGRESS) != 0 {
            set(&mut saved, PROGRESS, 0);
            changed = true;
        }

        if moved {
            keep_inputs(host, &mut saved, &inside);
        }
        let shown = [
            (MATERIAL, inside.first().map(|(stack, _)| stack)),
            (PREVIEW, recipe.as_ref().map(|recipe| &recipe.result)),
        ];
        let mut tell = false;
        for (key, stack) in shown {
            let stack = nbt::save(host, stack);
            if field(&saved, key) != Some(&stack) {
                saved.insert(key.into(), stack);
                tell = true;
            }
        }
        let power = recipe.as_ref().map_or(0, |recipe| recipe.power);
        let required = recipe.as_ref().map_or(0, |recipe| recipe.count);
        let numbers = [
            int(&saved, ENERGY),
            int(&saved, PROGRESS),
            power,
            total(&inside),
            required,
        ];
        let mut data = numbers.map(rules::split).concat();
        data.push(int(&saved, EJECTING));
        data.push(int_or(&saved, LIMITED, 1));
        let changed = changed || moved || tell;
        if changed {
            event.entity.items = items;
            event.entity.nbt = saved;
        }
        if changed || event.entity.data != data {
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
        if tell {
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(nbt::only(&event.entity.nbt, &[MATERIAL, PREVIEW]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        if config::get().compressor_renderer {
            let result = nbt::load(host, field(&event.entity.nbt, PREVIEW));
            display::hover(host, event.draw, result.as_ref(), 1.3);
        }
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let saved = &mut event.entity.nbt;
        match event.context.id {
            button::EJECT if total(&inputs(host, saved)) > 0 => {
                let ejecting = int(saved, EJECTING);
                set(saved, EJECTING, i32::from(ejecting == 0));
            }
            button::LIMIT => {
                let limited = int_or(saved, LIMITED, 1);
                set(saved, LIMITED, i32::from(limited == 0));
            }
            _ => {}
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            slots: SLOTS.map(Some).to_vec(),
            inventory_x: 8.0,
            inventory_y: 112.0,
            own_labels: true,
            own_background: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let (origin, numbers) = (event.origin, event.data);
        let number = |at| rules::join(numbers, at);
        let on = |at: usize| numbers.get(at).is_some_and(|&flag| flag != 0);
        let mouse = gui::mouse(origin);
        let draw = &mut *event.draw;
        gui::background(host, draw, origin, NAME, SIZE, (NAME, None), 8.0);
        gui::energy(
            draw,
            origin,
            alternator::BAR,
            number(data::ENERGY),
            CAPACITY,
        );
        let (count, required) = (number(data::COUNT), number(data::REQUIRED));
        if count > 0 && required > 0 {
            let filled = rules::bar(count, required, 26) + 1.0;
            gui::blit(draw, origin, NAME, [194.0, 19.0, filled, 10.0], BAR);
        }
        let progress = number(data::PROGRESS);
        if progress > 0 {
            let filled = rules::bar(progress, number(data::POWER), 24) + 1.0;
            gui::blit(draw, origin, NAME, [194.0, 0.0, filled, 16.0], ARROW);
        }
        if on(data::LIMITED) {
            let at = [LIMIT[0] - 1.0, LIMIT[1]];
            gui::blit(draw, origin, NAME, [203.0, 56.0, 9.0, 10.0], at);
        }
        if gui::over(mouse, EJECT, [11.0, 9.0]) {
            gui::blit(draw, origin, NAME, [195.0, 32.0, 11.0, 9.0], EJECT);
        }
        if gui::over(mouse, LIMIT, [8.0, 13.0]) {
            let top = if on(data::LIMITED) { 56.0 } else { 43.0 };
            gui::blit(draw, origin, NAME, [195.0, top, 8.0, 13.0], LIMIT);
        }
        let book = book(host, Side::Client);
        let result = |nth: usize| &book.compressions[nth].result;
        Self::panel(book.compressions.len()).draw(draw, origin, result);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let (at, numbers) = (event.at, event.data);
        let number = |at| rules::join(numbers, at);
        let on = |at: usize| numbers.get(at).is_some_and(|&flag| flag != 0);
        let energy = gui::energy_line(at, alternator::BAR, number(data::ENERGY), CAPACITY);
        event.lines.extend(energy);
        if gui::over(at, BAR, [27.0, 10.0]) {
            let count = number(data::COUNT);
            let material = gui::open_block(host)
                .and_then(|block| nbt::load(host, field(&block, MATERIAL)))
                .filter(|_| count > 0);
            event.lines.push(match material {
                Some(stack) => host.hover_name(&stack),
                None => gui::tip(host, "empty"),
            });
            let mut line = rules::grouped(count);
            if number(data::REQUIRED) > 0 {
                line = format!("{line} / {}", rules::grouped(number(data::REQUIRED)));
            }
            event.lines.push(format!("§7{line}"));
        }
        if number(data::POWER) > 0 && gui::over(at, ARROW, [24.0, 16.0]) {
            let [now, full] = [data::PROGRESS, data::POWER].map(|at| rules::grouped(number(at)));
            event.lines.push(format!("{now} / {full} FE"));
        }
        if gui::over(at, EJECT, [11.0, 9.0]) {
            let ejecting = on(data::EJECTING);
            let key = if ejecting { "ejecting" } else { "eject" };
            event.lines.push(gui::tip(host, key));
        }
        if gui::over(at, LIMIT, [8.0, 13.0]) {
            let limited = on(data::LIMITED);
            let key = if limited {
                "limited_input"
            } else {
                "unlimited_input"
            };
            event.lines.push(gui::tip(host, key));
        }
        let book = book(host, Side::Client);
        let panel = Self::panel(book.compressions.len());
        if let Some(recipe) = panel.hovered(at).and_then(|nth| book.compressions.get(nth)) {
            let catalyst = recipe.catalyst.shown.first();
            let more = vec![
                catalyst.map_or(String::new(), |stack| {
                    format!("+ {}", host.hover_name(stack))
                }),
                format!("{} FE", rules::grouped(recipe.power)),
                format!("{} FE/t", rules::grouped(recipe.rate)),
            ];
            let needs = std::iter::once((&recipe.need, recipe.count));
            event
                .lines
                .extend(panel::describe(host, &recipe.result, needs, more));
        }
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if gui::over(event.at, EJECT, [11.0, 9.0]) {
            return Some(button::EJECT);
        }
        if gui::over(event.at, LIMIT, [8.0, 13.0]) {
            return Some(button::LIMIT);
        }
        let panel = Self::panel(book(host, Side::Client).compressions.len());
        let pressed = panel.pressed(event.at, event.right);
        pressed.map(|_| button::NOTHING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_faces_the_player() {
        // A player looking south stands north of it.
        let ways = [0.0, 90.0, 180.0, -90.0, 359.0, -180.0].map(toward);
        assert_eq!(ways, ["north", "east", "south", "west", "north", "south"]);
    }

    fn pack(host: &mod_api::testing::FakeHost, count: i32) -> Compression {
        use crate::fill::testing::some;
        use crate::recipes::Need;
        Compression {
            id: "test:pack".into(),
            need: Need::exactly(some(host, "coal", 1).unwrap()),
            count,
            catalyst: Need::exactly(some(host, "stick", 1).unwrap()),
            result: some(host, "nether_star", 1).unwrap(),
            power: 10,
            rate: 1,
        }
    }

    #[test]
    fn it_takes_what_it_needs_and_gives_it_back() {
        use crate::fill::testing::{host, some};
        let host = host();
        let recipe = pack(&host, 100);
        let (mut slot, mut inside) = (some(&host, "coal", 64), vec![]);
        let absorb = |slot: &mut _, inside: &mut _, limited| {
            Compressor::absorb(&host, slot, inside, &recipe, limited)
        };
        assert!(absorb(&mut slot, &mut inside, true));
        assert_eq!((slot, total(&inside)), (None, 64));
        let mut slot = some(&host, "coal", 64);
        assert!(absorb(&mut slot, &mut inside, true));
        assert_eq!((slot.as_ref().unwrap().count(), total(&inside)), (28, 100));
        assert!(!absorb(&mut slot, &mut inside, true), "it has enough");
        assert!(absorb(&mut slot, &mut inside, false), "without the limit");
        assert_eq!((slot, total(&inside)), (None, 128));
        assert!(!absorb(&mut some(&host, "torch", 1), &mut inside, false));

        let mut out = None;
        assert!(Compressor::eject(&host, &mut out, &mut inside));
        assert!(!Compressor::eject(&host, &mut out, &mut inside), "no room");
        assert_eq!((out.unwrap().count(), total(&inside)), (64, 64));
        assert!(Compressor::eject(&host, &mut None, &mut inside));
        assert!(inside.is_empty());
    }
}
