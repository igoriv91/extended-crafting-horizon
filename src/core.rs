//! The Crafting Core and its pedestals: joins the items around it into the one on it, with power.
use std::sync::Arc;

use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityRef, BlockEntitySubmitEvent,
    BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockKey, BlockPart, CanPlaceItemEvent, ClientHost, HasAnalogOutputEvent, Host,
    HostTransaction, InteractionResult, ItemStack, LevelHost, LevelRef, MenuPart,
    MenuSlotRulesEvent, ModContainer, ParticleKey, ParticleOptions, Registrar, Screen,
    ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, SoundSource,
    UseItemOnEvent, UseWithoutItemEvent,
};

use crate::gui::{self, button};
use crate::nbt::{self, Compound, field, int, set};
use crate::panel::{self, Panel};
use crate::recipes::{Combination, Side, book};
use crate::{alternator, display, rules};

const CORE: &str = "crafting_core";
const PEDESTAL: &str = "pedestal";
const CAPACITY: i32 = 5_000_000;
/// How far pedestals may be, in blocks each way.
const REACH: i32 = 3;
const SIZE: [f32; 2] = [176.0, 194.0];
const ARROW: [f32; 2] = [116.0, 47.0];
const OUT: [f32; 2] = [148.0, 47.0];
const WHITE: u32 = 0xFFFF_FFFF;

const ENERGY: &str = "energy";
const PROGRESS: &str = "Progress";
/// For clients: the item on the block, and what the core is making.
const SHOWN: &str = "Shown";
const PREVIEW: &str = "Preview";

/// Where each number is in the menu's data slots.
mod data {
    pub const ENERGY: usize = 0;
    pub const PROGRESS: usize = 2;
    pub const POWER: usize = 4;
    pub const RATE: usize = 6;
    pub const PEDESTALS: usize = 8;
    pub const FOUND: usize = 9;
}

#[derive(Clone, Copy)]
struct Particles {
    smoke: ParticleKey,
    rod: ParticleKey,
    swirl: ParticleKey,
    item: ParticleKey,
}

pub fn register(r: &mut dyn Registrar) {
    let [core, pedestal] = [CORE, PEDESTAL].map(|name| r.block_key(&crate::id(name)));
    let particles = Particles {
        smoke: r.particle_key("minecraft:smoke"),
        rod: r.particle_key("minecraft:end_rod"),
        swirl: r.particle_key("minecraft:entity_effect"),
        item: r.particle_key("minecraft:item"),
    };
    r.block_part(core, Clicks { core: true });
    r.block_part(pedestal, Clicks { core: false });
    let holder = |menu| ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: vec![0],
        menu,
    };
    let kind = r.block_entity_type(CORE).blocks(&[CORE]).build();
    r.block_entity_part(
        &kind,
        Core {
            pedestal,
            particles,
        },
    )
    .expect("the core is this mod's block entity type");
    r.menu_part(&crate::id(CORE), Hidden);
    r.block_container(&core, holder(Some(crate::id(CORE))));
    r.block_energy(&core, alternator::buffer(CAPACITY));
    let kind = r.block_entity_type(PEDESTAL).blocks(&[PEDESTAL]).build();
    r.block_entity_part(&kind, Pedestal)
        .expect("the pedestal is this mod's block entity type");
    r.block_container(&pedestal, holder(None));
}

/// The core's item goes in and out by clicking the block, not through its screen.
struct Hidden;

#[mod_api::horizon_part]
impl MenuPart for Hidden {
    fn menu_slot_rules(&self, _: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == mod_api::MenuContainer::Main {
            event.may_place = false;
        }
    }
}

struct Clicks {
    core: bool,
}

impl Clicks {
    /// Whether a click on this side moves the item, rather than opening the core's screen.
    fn moves(&self, face: [i32; 3]) -> bool {
        !self.core || face == [0, 1, 0]
    }

    fn swap(
        host: &mut dyn ServerHost,
        player: u128,
        pos: [i32; 3],
        stack: Option<&ItemStack>,
    ) -> Option<InteractionResult> {
        let player = host.player(player)?;
        let level = player.entity().level(host)?;
        let block = host.block_entity(level, pos)?;
        let there = block.item_slot(host, 0).ok()?;
        let (now, sound) = match (&there, stack) {
            (Some(_), _) => (None, false),
            (None, Some(stack)) => (stack.clone().split(1).taken, true),
            (None, None) => return Some(InteractionResult::Pass),
        };
        if sound {
            let hand = player.selected_slot(host)?;
            let left = stack?.clone().split(1).remainder;
            player.set_inventory_slot(host, hand as u32, left).ok()?;
        }
        host.transaction(|host, tx| {
            let placed = block.set_item_slot(host, tx, 0, now);
            placed.map_err(drop)?.then_some(()).ok_or(())
        })
        .ok()?;
        let _ = block.set_changed(host);
        if let Some(there) = there {
            let at = player.entity().position(host)?;
            let _ = level.spawn_item(host, at[0], at[1], at[2], there, 0);
        } else {
            let at = pos.map(|axis| f64::from(axis) + 0.5);
            let sound = "minecraft:entity.item.pickup";
            let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockPart for Clicks {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        if click.hand != mod_api::Hand::Main || !self.moves(click.hit.face) {
            return None;
        }
        Self::swap(host, click.player, click.pos, click.stack)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        if !self.moves(click.hit.face) {
            return None;
        }
        Self::swap(host, click.player, click.pos, None)
    }

    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, host: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let saved = host.block_entity_data_at(pos);
        let shown = saved.as_ref().and_then(|saved| field(saved, SHOWN));
        let holds = matches!(shown, Some(nbt::Tag::Compound(stack)) if !stack.is_empty());
        event.output = if holds { 15 } else { 0 };
    }
}

/// Keeps one item on the block, and tells clients which. What came on top of it is dropped.
fn hold(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) -> bool {
    let mut changed = false;
    if let Some(stack) = event.entity.items[0].take_if(|stack| stack.count() > 1) {
        let split = stack.split(1);
        event.entity.items[0] = split.taken;
        let over = split.remainder.into_iter().collect();
        crate::inventory::give(host, None, event.pos, over);
        changed = true;
    }
    let shown = nbt::save(host, event.entity.items[0].as_ref());
    if field(&event.entity.nbt, SHOWN) != Some(&shown) {
        event.entity.nbt.insert(SHOWN.into(), shown);
        host.block_entity_sync(event.pos);
        changed = true;
    }
    changed
}

struct Pedestal;

#[mod_api::horizon_part]
impl BlockPart for Pedestal {}

#[mod_api::horizon_part]
impl BlockEntityPart for Pedestal {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.entity.items.first().is_some_and(Option::is_none))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = if hold(host, event) {
            BlockEntityTickReply::Changed
        } else {
            BlockEntityTickReply::Unchanged
        };
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(nbt::only(&event.entity.nbt, &[SHOWN]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let stack = nbt::load(host, field(&event.entity.nbt, SHOWN));
        display::hover(host, event.draw, stack.as_ref(), 1.2);
    }
}

struct Core {
    pedestal: BlockKey,
    particles: Particles,
}

/// A pedestal and what is on it.
type Around = Vec<([i32; 3], BlockEntityRef, Option<ItemStack>)>;

impl Core {
    fn around(&self, host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Around {
        let reach = -REACH..=REACH;
        let cells = reach
            .clone()
            .flat_map(|z| reach.clone().map(move |x| [pos[0] + x, pos[1], pos[2] + z]));
        cells
            .filter(|&at| level.block(host, at) == Some(self.pedestal))
            .filter_map(|at| {
                let block = host.block_entity(level, at)?;
                Some((at, block, block.item_slot(host, 0).ok()?))
            })
            .collect()
    }

    fn finish(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        around: &Around,
    ) -> bool {
        let used = host.transaction(|host, tx| {
            for (_, block, stack) in around {
                let Some(stack) = stack else {
                    continue;
                };
                let left = host.item_crafting_remainder(stack);
                block.set_item_slot(host, tx, 0, left).map_err(drop)?;
            }
            Ok::<_, ()>(())
        });
        if used.is_err() {
            return false;
        }
        for (at, block, stack) in around {
            if stack.is_some() {
                let _ = block.set_changed(host);
                self.puff(host, level, *at, self.particles.smoke, 20);
            }
        }
        self.puff(host, level, pos, self.particles.rod, 50);
        true
    }

    fn puff(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        kind: ParticleKey,
        count: i32,
    ) {
        let kind = ParticleOptions::simple(kind);
        let at = above(pos, 1.1);
        level.send_particles(host, &kind, None, at, [0.0; 3], 0.1, count);
    }

    /// Swirls over the core, and at the end the items fly in from the pedestals.
    fn swirl(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        around: &Around,
        ending: bool,
    ) {
        let time = level.game_time(host).unwrap_or(0);
        let color = rules::rainbow((time.wrapping_mul(37) % 360) as f32 / 360.0);
        let channel = |shift: u32| (color >> shift & 0xFF) as f32 / 255.0;
        let color = [channel(16), channel(8), channel(0), 1.0];
        let kind = ParticleOptions::colored(self.particles.swirl, color);
        level.send_particles(host, &kind, None, above(pos, 1.15), [0.1; 3], 0.0, 2);
        if !ending {
            return;
        }
        for (at, _, stack) in around {
            let Some(stack) = stack else {
                continue;
            };
            let kind = ParticleOptions::item_stack(self.particles.item, stack.clone());
            let way = std::array::from_fn(|axis| f64::from(pos[axis] - at[axis]));
            // No count: one particle that flies this way.
            level.send_particles(host, &kind, None, above(*at, 1.2), way, 0.12, 0);
        }
    }

    fn panel(count: usize) -> Panel<'static> {
        Panel {
            screen: CORE,
            size: SIZE,
            count,
        }
    }
}

fn above(pos: [i32; 3], height: f64) -> [f64; 3] {
    let [x, y, z] = pos.map(f64::from);
    [x + 0.5, y + height, z + 0.5]
}

#[mod_api::horizon_part]
impl BlockPart for Core {}

#[mod_api::horizon_part]
impl BlockEntityPart for Core {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.entity.items.first().is_some_and(Option::is_none))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let mut changed = hold(host, event);
        let around = self.around(host, level, pos);
        let center = event.entity.items[0].clone();
        let found: Option<Arc<Combination>> = center.as_ref().and_then(|center| {
            let there: Vec<ItemStack> = around
                .iter()
                .filter_map(|(_, _, stack)| stack.clone())
                .collect();
            let book = book(host, Side::Server);
            let mut fitting = book.combinations.iter();
            fitting
                .find(|recipe| recipe.made_by(host, center, &there))
                .cloned()
        });
        let saved = &mut event.entity.nbt;
        let mut progress = int(saved, PROGRESS);
        if let Some(recipe) = &found {
            let energy = int(saved, ENERGY);
            let step = recipe.rate.min(recipe.power - progress).min(energy).max(0);
            if step > 0 {
                progress += step;
                set(saved, ENERGY, energy - step);
                changed = true;
            }
            if progress >= recipe.power {
                if self.finish(host, level, pos, &around) {
                    event.entity.items[0] = Some(recipe.result.clone());
                    progress = 0;
                    changed = true;
                }
            } else if step > 0 {
                let ending = recipe.power - progress <= recipe.rate.saturating_mul(40);
                self.swirl(host, level, pos, &around, ending);
            }
        } else {
            progress = 0;
        }
        let saved = &mut event.entity.nbt;
        if int(saved, PROGRESS) != progress {
            set(saved, PROGRESS, progress);
            changed = true;
        }
        let preview = nbt::save(host, found.as_ref().map(|recipe| &recipe.result));
        if field(saved, PREVIEW) != Some(&preview) {
            saved.insert(PREVIEW.into(), preview);
            host.block_entity_sync(pos);
            changed = true;
        }
        let power = found.as_ref().map_or(0, |recipe| recipe.power);
        let rate = found.as_ref().map_or(0, |recipe| recipe.rate);
        let numbers = [int(saved, ENERGY), progress, power, rate];
        let mut data = numbers.map(rules::split).concat();
        data.push(around.len() as i32);
        data.push(found.is_some().into());
        if changed || event.entity.data != data {
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(nbt::only(&event.entity.nbt, &[SHOWN, PREVIEW]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let stack = nbt::load(host, field(&event.entity.nbt, SHOWN));
        display::hover(host, event.draw, stack.as_ref(), 1.2);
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
        let (origin, numbers) = (event.origin, event.data);
        let number = |at| rules::join(numbers, at);
        let flag = |at: usize| numbers.get(at).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        gui::background(host, draw, origin, CORE, SIZE, (CORE, None), 8.0);
        let (energy, power) = (number(data::ENERGY), number(data::POWER));
        gui::energy(draw, origin, alternator::BAR, energy, CAPACITY);
        let progress = number(data::PROGRESS);
        if progress > 0 {
            let filled = rules::bar(progress, power, 24) + 1.0;
            gui::blit(draw, origin, CORE, [194.0, 0.0, filled, 16.0], ARROW);
        }
        let preview =
            gui::open_block(host).and_then(|block| nbt::load(host, field(&block, PREVIEW)));
        if let Some(result) = preview {
            gui::item(draw, origin, &result, OUT);
        }
        let mut line = |key: &str, word: &str, y: f32| {
            let key = format!("screen.extendedcrafting.crafting_core.{key}");
            let text = gui::tr_with(host, &key, &[word]);
            let at = [origin[0] + 27.0, origin[1] + y];
            draw.text_scaled(&text, at, WHITE, false, 0.75);
        };
        line("pedestals", &flag(data::PEDESTALS).to_string(), 27.0);
        if flag(data::FOUND) == 0 {
            line("no_recipe", "", 42.0);
        } else {
            let cost = format!("{} FE", rules::grouped(power));
            let rate = format!("{} FE/t", rules::grouped(number(data::RATE)));
            line("power_cost", &cost, 42.0);
            line("power_rate", &rate, 49.5);
            if energy < number(data::RATE) {
                line("no_power", "", 64.5);
            }
        }
        let book = book(host, Side::Client);
        let result = |nth: usize| &book.combinations[nth].result;
        Self::panel(book.combinations.len()).draw(event.draw, origin, result);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let energy = rules::join(event.data, data::ENERGY);
        let line = gui::energy_line(event.at, alternator::BAR, energy, CAPACITY);
        event.lines.extend(line);
        if gui::over(event.at, OUT, [16.0; 2]) {
            let result =
                gui::open_block(host).and_then(|block| nbt::load(host, field(&block, PREVIEW)));
            event
                .lines
                .extend(result.map(|result| host.hover_name(&result)));
        }
        let book = book(host, Side::Client);
        let panel = Self::panel(book.combinations.len());
        if let Some(recipe) = panel
            .hovered(event.at)
            .and_then(|nth| book.combinations.get(nth))
        {
            let needs = std::iter::once(&recipe.input).chain(&recipe.needs);
            let more = vec![
                format!("{} FE", rules::grouped(recipe.power)),
                format!("{} FE/t", rules::grouped(recipe.rate)),
            ];
            let needs = needs.map(|need| (need, 1));
            event
                .lines
                .extend(panel::describe(host, &recipe.result, needs, more));
        }
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let panel = Self::panel(book(host, Side::Client).combinations.len());
        let pressed = panel.pressed(event.at, event.right);
        pressed.map(|_| button::NOTHING)
    }
}
