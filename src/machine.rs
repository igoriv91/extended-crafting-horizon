//! Everything with a grid that crafts by itself: the auto tables, the Ender and Flux Crafters and
//! their automatic versions.
use std::sync::Arc;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockKey, BlockPart, CanPlaceItemEvent, ClientHost, Direction, Host,
    HostTransaction, ITEMS, ItemStack, LevelRef, MenuButtonEvent, ModContainer, ParticleKey,
    Registrar, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent,
    ServerHost,
};

use crate::gui::{self, button};
use crate::inventory::{combines, give, most, put};
use crate::nbt::{self, Compound, int, int_or, set};
use crate::panel::{self, Panel};
use crate::recipes::{self, Book, Craft, Found, Side, book};
use crate::saved::{self, Saved};
use crate::{alternator, config, looks, rules, table};

const ENERGY: &str = "energy";
const PROGRESS: &str = "Progress";
const REQUIRED: &str = "Required";
const RUNNING: &str = "Running";

/// Where the menu's data slots start.
const DATA_ENERGY: usize = 0;
const DATA_PROGRESS: usize = 2;
const DATA_REQUIRED: usize = 4;
const DATA_RUNNING: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// An auto table of this tier.
    Table(usize),
    Ender,
    Flux,
}

struct Layout {
    name: &'static str,
    kind: Kind,
    /// The energy buffer of the ones that fill themselves.
    capacity: Option<i32>,
    title: &'static str,
    size: [f32; 2],
    grid: [f32; 2],
    out: [f32; 2],
    inventory: [f32; 2],
    energy: [f32; 2],
    /// The three recipe buttons.
    recipes: [f32; 2],
    /// An auto table's button to stop it, and where it shows the chosen recipe's result; a
    /// crafter's arrow.
    progress: [f32; 2],
    ghost: [f32; 2],
}

const MACHINES: [Layout; 8] = [
    Layout {
        name: "basic_auto_table",
        kind: Kind::Table(1),
        capacity: Some(500_000),
        title: "basic_table",
        size: [176.0, 194.0],
        grid: [33.0, 30.0],
        out: [129.0, 78.0],
        inventory: [8.0, 112.0],
        energy: [7.0, 17.0],
        recipes: [132.0, 7.0],
        progress: [130.0, 59.0],
        ghost: [129.0, 34.0],
    },
    Layout {
        name: "advanced_auto_table",
        kind: Kind::Table(2),
        capacity: Some(1_000_000),
        title: "advanced_table",
        size: [186.0, 206.0],
        grid: [26.0, 18.0],
        out: [154.0, 81.0],
        inventory: [13.0, 124.0],
        energy: [7.0, 23.0],
        recipes: [142.0, 7.0],
        progress: [155.0, 62.0],
        ghost: [154.0, 37.0],
    },
    Layout {
        name: "elite_auto_table",
        kind: Kind::Table(3),
        capacity: Some(2_000_000),
        title: "elite_table",
        size: [220.0, 242.0],
        grid: [27.0, 18.0],
        out: [191.0, 115.0],
        inventory: [30.0, 160.0],
        energy: [7.0, 41.0],
        recipes: [176.0, 7.0],
        progress: [192.0, 96.0],
        ghost: [191.0, 71.0],
    },
    Layout {
        name: "ultimate_auto_table",
        kind: Kind::Table(4),
        capacity: Some(4_000_000),
        title: "ultimate_table",
        size: [254.0, 278.0],
        grid: [27.0, 18.0],
        out: [225.0, 133.0],
        inventory: [47.0, 196.0],
        energy: [7.0, 59.0],
        recipes: [210.0, 7.0],
        progress: [226.0, 114.0],
        ghost: [225.0, 89.0],
    },
    Layout {
        name: "ender_crafter",
        kind: Kind::Ender,
        capacity: None,
        title: "ender_crafter",
        size: [176.0, 170.0],
        grid: [30.0, 18.0],
        out: [124.0, 36.0],
        inventory: [8.0, 88.0],
        energy: [0.0; 2],
        recipes: [0.0; 2],
        progress: [89.0, 36.0],
        ghost: [0.0; 2],
    },
    Layout {
        name: "auto_ender_crafter",
        kind: Kind::Ender,
        capacity: Some(500_000),
        title: "ender_crafter",
        size: [176.0, 194.0],
        grid: [33.0, 30.0],
        out: [127.0, 48.0],
        inventory: [8.0, 112.0],
        energy: [7.0, 17.0],
        recipes: [132.0, 7.0],
        progress: [92.0, 48.0],
        ghost: [127.0, 48.0],
    },
    Layout {
        name: "flux_crafter",
        kind: Kind::Flux,
        capacity: None,
        title: "flux_crafter",
        size: [176.0, 170.0],
        grid: [30.0, 18.0],
        out: [124.0, 36.0],
        inventory: [8.0, 88.0],
        energy: [0.0; 2],
        recipes: [0.0; 2],
        progress: [89.0, 36.0],
        ghost: [0.0; 2],
    },
    Layout {
        name: "auto_flux_crafter",
        kind: Kind::Flux,
        capacity: Some(500_000),
        title: "flux_crafter",
        size: [176.0, 194.0],
        grid: [33.0, 30.0],
        out: [127.0, 48.0],
        inventory: [8.0, 112.0],
        energy: [7.0, 17.0],
        recipes: [132.0, 7.0],
        progress: [92.0, 48.0],
        ghost: [127.0, 48.0],
    },
];

pub fn register(r: &mut dyn Registrar) {
    let portal = r.particle_key("minecraft:portal");
    let [ender, flux] =
        ["ender_alternator", "flux_alternator"].map(|name| r.block_key(&crate::id(name)));
    for layout in MACHINES {
        let name = layout.name;
        let out = layout.side().pow(2);
        let capacity = layout.capacity;
        let block = r.block_key(&crate::id(name));
        let kind = r.block_entity_type(name).blocks(&[name]).build();
        let machine = Machine {
            alternator: if layout.kind == Kind::Flux {
                flux
            } else {
                ender
            },
            layout,
            portal,
        };
        r.block_entity_part(&kind, machine)
            .expect("a machine is this mod's block entity type");
        r.block_container(
            &block,
            ModContainer {
                slots: out + 1,
                faces: std::array::from_fn(|_| vec![out]),
                inputs: vec![],
                outputs: vec![out],
                menu: Some(crate::id(name)),
            },
        );
        if let Some(capacity) = capacity {
            r.block_energy(&block, alternator::buffer(capacity));
        }
    }
}

impl Layout {
    fn side(&self) -> usize {
        match self.kind {
            Kind::Table(tier) => rules::side(tier),
            Kind::Ender | Kind::Flux => 3,
        }
    }

    fn crafts<'a>(&self, book: &'a Book) -> &'a [Arc<Craft>] {
        match self.kind {
            Kind::Table(_) => &book.tables,
            Kind::Ender => &book.ender,
            Kind::Flux => &book.flux,
        }
    }

    fn listed<'a>(&self, book: &'a Book) -> Vec<(usize, &'a Craft)> {
        let crafts = self.crafts(book).iter().map(AsRef::as_ref).enumerate();
        crafts
            .filter(|(_, craft)| match self.kind {
                Kind::Table(tier) => craft.fits_table(tier),
                Kind::Ender | Kind::Flux => craft.least_tier() == 1,
            })
            .collect()
    }

    fn insert_rate(&self) -> i32 {
        let on = config::get();
        match self.kind {
            Kind::Table(_) => on.auto_insert_rate,
            Kind::Ender => on.ender_insert_rate,
            Kind::Flux => on.flux_insert_rate,
        }
    }

    /// The button for recipe `nth`.
    fn choice(&self, nth: usize) -> [f32; 2] {
        [self.recipes[0] + 13.0 * nth as f32, self.recipes[1]]
    }

    fn choice_at(&self, at: [f32; 2]) -> Option<usize> {
        self.capacity?;
        (0..saved::COUNT).find(|&nth| gui::over(at, self.choice(nth), [11.0; 2]))
    }

    fn panel(&self, count: usize) -> Panel<'static> {
        Panel {
            screen: self.name,
            size: self.size,
            count,
        }
    }
}

struct Machine {
    layout: Layout,
    alternator: BlockKey,
    portal: ParticleKey,
}

impl Machine {
    fn find(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        grid: &[Option<ItemStack>],
    ) -> Option<Found> {
        if let Some(known) = looks::known(host, pos, grid) {
            return known;
        }
        let found = self.look_up(host, level, grid);
        looks::keep(host, pos, grid, found.clone());
        found
    }

    fn look_up(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        grid: &[Option<ItemStack>],
    ) -> Option<Found> {
        if let Kind::Table(tier) = self.layout.kind {
            return recipes::table(host, level, tier, grid);
        }
        let book = book(host, Side::Server);
        recipes::crafter(host, self.layout.crafts(&book), grid).map(Found::Ours)
    }

    /// Works one tick. Whether anything changed.
    fn work(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        items: &mut [Option<ItemStack>],
        saved: &mut Compound,
    ) -> bool {
        let out = items.len() - 1;
        let stopped = int_or(saved, RUNNING, 1) == 0;
        let found = self
            .find(host, level, pos, &items[..out])
            .filter(|found| !stopped && self.is_chosen(host, saved, found));
        let Some(found) = found else {
            return rest(saved);
        };
        let result = found.result().clone();
        let room = combines(host, items[out].as_ref(), &result);
        let on = config::get();
        let (step, required) = match (self.layout.kind, &found) {
            (Kind::Table(tier), _) => {
                let energy = int(saved, ENERGY);
                if energy < on.auto_rate || !room {
                    return false;
                }
                set(saved, ENERGY, energy - on.auto_rate);
                (1, on.auto_time.saturating_mul(tier as i32))
            }
            (_, Found::Normal { .. }) => return rest(saved),
            (kind, Found::Ours(craft)) => {
                if !room {
                    // The Ender Crafter starts over, the Flux Crafter too.
                    return rest(saved);
                }
                let mut at = alternator::around(host, level, pos, self.alternator);
                if kind == Kind::Flux {
                    at = alternator::charged(host, level, at, craft.rate);
                }
                if at.is_empty() {
                    return false;
                }
                alternator::sparkle(host, level, &at, self.portal);
                let count = at.len();
                if kind == Kind::Ender {
                    let ticks = rules::ender_ticks(craft.seconds, on.effectiveness, count);
                    (1, ticks)
                } else {
                    alternator::drain(host, level, &at, craft.rate);
                    let step = craft.rate.saturating_mul(count as i32);
                    (step, craft.power)
                }
            }
        };
        let progress = int(saved, PROGRESS).saturating_add(step);
        set(saved, REQUIRED, required);
        if progress < required {
            set(saved, PROGRESS, progress);
            return true;
        }
        set(saved, PROGRESS, 0);
        let normal = match &found {
            Found::Normal { left, .. } => Some(left.as_slice()),
            Found::Ours(_) => None,
        };
        let over = recipes::use_up(host, &mut items[..out], normal);
        put(&mut items[out], result);
        give(host, None, pos, over);
        true
    }

    /// With a recipe chosen, a crafter makes nothing else.
    fn is_chosen(&self, host: &dyn Host, saved: &Compound, found: &Found) -> bool {
        let (Kind::Ender | Kind::Flux, Found::Ours(craft)) = (self.layout.kind, found) else {
            return true;
        };
        let Some(nth) = saved::selected(saved) else {
            return true;
        };
        let chosen = saved::read(host, saved, nth, 9);
        let made = recipes::crafter(host, std::slice::from_ref(craft), &chosen.cells);
        made.is_some()
    }

    /// Takes one item for the chosen recipe out of the inventory above.
    fn feed(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        items: &mut [Option<ItemStack>],
        saved: &mut Compound,
    ) -> bool {
        let (energy, rate) = (int(saved, ENERGY), self.layout.insert_rate());
        let Some(nth) = saved::selected(saved).filter(|_| energy >= rate) else {
            return false;
        };
        let cells = items.len() - 1;
        let recipe = saved::read(host, saved, nth, cells);
        if recipe.is_empty() {
            return false;
        }
        let above = [pos[0], pos[1] + 1, pos[2]];
        let Some(source) = level.capability(host, &ITEMS, above, Some(Direction::Down)) else {
            return false;
        };
        for index in 0..source.size(host) {
            let Some(resource) = source.resource(host, index) else {
                continue;
            };
            let slots: Vec<rules::Feed> = recipe
                .cells
                .iter()
                .zip(items.iter())
                .map(|(wanted, there)| rules::Feed {
                    belongs: wanted
                        .as_ref()
                        .is_some_and(|wanted| resource.matches(wanted))
                        && there.as_ref().is_none_or(|there| resource.matches(there)),
                    count: there.as_ref().map_or(0, ItemStack::count),
                    most: most(host, resource.as_stack()),
                })
                .collect();
            let Some(slot) = rules::feed(&slots) else {
                continue;
            };
            let taken = host.transaction(|host, tx| {
                let taken = source.extract(host, tx, index, &resource, 1);
                if taken == 1 { Ok(()) } else { Err(()) }
            });
            if taken.is_ok()
                && let Some(one) = resource.to_stack(1)
            {
                put(&mut items[slot], one);
                set(saved, ENERGY, energy - rate);
                return true;
            }
        }
        false
    }

    fn data(&self, saved: &Compound) -> Vec<i32> {
        let numbers = [ENERGY, PROGRESS, REQUIRED].map(|key| rules::split(int(saved, key)));
        let mut data = numbers.concat();
        data.push(int_or(saved, RUNNING, 1));
        data
    }

    /// Remembers what is in the grid as recipe `nth`, or forgets that recipe.
    fn keep(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, nth: usize) {
        let cells = event.entity.items.len() - 1;
        let known = saved::read(host, &event.entity.nbt, nth, cells);
        if !known.is_empty() {
            let nothing = Saved::default();
            saved::write(host, &mut event.entity.nbt, nth, &nothing);
            if saved::selected(&event.entity.nbt) == Some(nth) {
                saved::select(&mut event.entity.nbt, nth);
            }
            return;
        }
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let grid = event.entity.items[..cells].to_vec();
        let found = self.find(host, level, event.context.pos, &grid);
        let result = found.map(|found| found.result().clone());
        let saved = Saved::of(&grid, result);
        saved::write(host, &mut event.entity.nbt, nth, &saved);
    }

    fn choice_lines(&self, host: &dyn ClientHost, nth: usize) -> Vec<String> {
        let Some(machine) = gui::open_block(host) else {
            return vec![];
        };
        let recipe = saved::read(host, &machine, nth, self.layout.side().pow(2));
        let selected = saved::selected(&machine) == Some(nth);
        let selected = selected.then(|| format!("§a{}", gui::tip(host, "selected")));
        let help = |key| format!("§f{}", gui::tip(host, key));
        if recipe.is_empty() {
            let help = help("auto_table_save_recipe");
            return selected.into_iter().chain([help]).collect();
        }
        let result = recipe.result.map(|result| host.hover_name(&result));
        let help = help("auto_table_delete_recipe");
        result.into_iter().chain(selected).chain([help]).collect()
    }
}

/// Drops the progress. Whether there was any.
fn rest(saved: &mut Compound) -> bool {
    let worked = int(saved, PROGRESS) != 0;
    if worked {
        set(saved, PROGRESS, 0);
    }
    worked
}

#[mod_api::horizon_part]
impl BlockPart for Machine {}

#[mod_api::horizon_part]
impl BlockEntityPart for Machine {
    fn can_place_item(&self, _: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let pos = event.pos;
        let mut items = event.entity.items.clone();
        let mut saved = event.entity.nbt.clone();
        let mut changed = self.work(host, level, pos, &mut items, &mut saved);
        if self.layout.capacity.is_some() {
            changed |= self.feed(host, level, pos, &mut items, &mut saved);
        }
        let data = self.data(&saved);
        if changed {
            event.entity.items = items;
            event.entity.nbt = saved;
        } else if event.entity.data == data {
            return;
        }
        event.entity.data = data;
        *event.reply = BlockEntityTickReply::Changed;
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let keys = [saved::RECIPES, saved::SELECTED];
        Some(nbt::only(&event.entity.nbt, &keys))
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let auto = self.layout.capacity.is_some();
        let nth = |first: i32| {
            let nth = usize::try_from(event.context.id - first).ok()?;
            (auto && nth < saved::COUNT).then_some(nth)
        };
        match event.context.id {
            button::RUN if matches!(self.layout.kind, Kind::Table(_)) => {
                let running = int_or(&event.entity.nbt, RUNNING, 1);
                set(&mut event.entity.nbt, RUNNING, 1 - running.clamp(0, 1));
            }
            button::FILL.. => {
                let book = book(host, Side::Server);
                let crafts = self.layout.crafts(&book);
                table::lay_out(host, event, crafts, self.layout.side());
            }
            _ => {
                if let Some(nth) = nth(button::SELECT) {
                    saved::select(&mut event.entity.nbt, nth);
                } else if let Some(nth) = nth(button::KEEP) {
                    self.keep(host, event, nth);
                } else {
                    return;
                }
                host.block_entity_sync(event.context.pos);
            }
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let layout = &self.layout;
        let grid = gui::grid(layout.side(), layout.grid);
        Some(Screen {
            width: layout.size[0],
            height: layout.size[1],
            slots: grid.chain([layout.out]).map(Some).collect(),
            inventory_x: layout.inventory[0],
            inventory_y: layout.inventory[1],
            own_labels: true,
            own_background: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let (layout, origin, data) = (&self.layout, event.origin, event.data);
        let left = layout.inventory[0];
        // The original writes the title beside the energy bar.
        let title = (layout.title, Some(layout.grid[0]));
        let draw = &mut *event.draw;
        gui::background(host, draw, origin, layout.name, layout.size, title, left);
        let now = rules::join(data, DATA_PROGRESS);
        let full = rules::join(data, DATA_REQUIRED);
        let at = layout.progress;
        if let Kind::Table(_) = layout.kind {
            let running = data.get(DATA_RUNNING).copied().unwrap_or(1) != 0;
            if running {
                let done = rules::bar(now, full, 16);
                let at = [at[0] - 1.0, at[1] - 1.0];
                gui::blit(draw, origin, layout.name, [194.0, 0.0, 13.0, done], at);
            } else {
                gui::blit(draw, origin, layout.name, [194.0, 18.0, 13.0, 13.0], at);
            }
        } else if now > 0 {
            let done = rules::bar(now, full.max(now), 24) + 1.0;
            gui::blit(draw, origin, layout.name, [194.0, 0.0, done, 16.0], at);
        }
        let machine = gui::open_block(host);
        if let Some(capacity) = layout.capacity {
            let energy = rules::join(data, DATA_ENERGY);
            gui::energy(draw, origin, layout.energy, energy, capacity);
            let selected = machine.as_ref().and_then(saved::selected);
            let hovered = layout.choice_at(gui::mouse(origin));
            for nth in 0..saved::COUNT {
                let row = if hovered == Some(nth) {
                    22.0
                } else if selected == Some(nth) {
                    0.0
                } else {
                    11.0
                };
                let first = match layout.kind {
                    Kind::Table(_) => 0.0,
                    Kind::Ender => 33.0,
                    Kind::Flux => 66.0,
                };
                let from = [11.0 * nth as f32, first + row, 11.0, 11.0];
                gui::blit(draw, origin, "widgets", from, layout.choice(nth));
            }
            if let (Some(machine), Some(nth)) = (&machine, selected) {
                let recipe = saved::read(host, machine, nth, layout.side().pow(2));
                self.draw_chosen(host, draw, origin, &recipe);
            }
        }
        let book = book(host, Side::Client);
        let crafts = layout.listed(&book);
        if let Some(craft) = panel::chosen(layout.name, &crafts) {
            panel::ghosts(host, draw, origin, craft, layout.side(), layout.grid);
        }
        let result = |nth: usize| &crafts[nth].1.result;
        layout.panel(crafts.len()).draw(draw, origin, result);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let (layout, at) = (&self.layout, event.at);
        if let Some(capacity) = layout.capacity {
            let energy = rules::join(event.data, DATA_ENERGY);
            let line = gui::energy_line(at, layout.energy, energy, capacity);
            event.lines.extend(line);
        }
        if let Some(nth) = layout.choice_at(at) {
            event.lines.extend(self.choice_lines(host, nth));
        }
        if matches!(layout.kind, Kind::Table(_)) && gui::over(at, layout.progress, [13.0; 2]) {
            event.lines.push(gui::tip(host, "toggle_auto_crafting"));
        }
        let book = book(host, Side::Client);
        let crafts = layout.listed(&book);
        let Some(nth) = layout.panel(crafts.len()).hovered(at) else {
            return;
        };
        let craft = crafts[nth].1;
        let more = match layout.kind {
            Kind::Table(_) => vec![],
            Kind::Ender => {
                let seconds = craft.seconds.to_string();
                let key = "tooltip.extendedcrafting.seconds";
                vec![gui::tr_with(host, key, &[&seconds])]
            }
            Kind::Flux => {
                let rate = format!("{} FE/t", rules::grouped(craft.rate));
                let key = "tooltip.extendedcrafting.per_alternator";
                vec![
                    format!("{} FE", rules::grouped(craft.power)),
                    gui::tr_with(host, key, &[&rate]),
                ]
            }
        };
        event.lines.extend(table::craft_lines(host, craft, more));
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let (layout, at) = (&self.layout, event.at);
        if let Some(nth) = layout.choice_at(at) {
            let shift = host.modifiers().shift();
            let first = if shift { button::KEEP } else { button::SELECT };
            return Some(first + nth as i32);
        }
        if matches!(layout.kind, Kind::Table(_)) && gui::over(at, layout.progress, [13.0; 2]) {
            return Some(button::RUN);
        }
        let book = book(host, Side::Client);
        let crafts = layout.listed(&book);
        let panel = layout.panel(crafts.len());
        panel::choose(host, &panel, &crafts, at, event.right)
    }
}

impl Machine {
    /// Shows the chosen recipe faintly: in the empty cells, and its result.
    fn draw_chosen(
        &self,
        host: &dyn ClientHost,
        draw: &mut dyn mod_api::DrawContext,
        origin: [f32; 2],
        recipe: &Saved,
    ) {
        let layout = &self.layout;
        let menu = host.screen_menu();
        let empty = |slot| menu.and_then(|menu| menu.slot(host, slot)) == Some(None);
        for (cell, stack) in recipe.cells.iter().enumerate() {
            if let Some(stack) = stack.as_ref().filter(|_| empty(cell)) {
                let at = gui::cell_at(layout.side(), layout.grid, cell);
                gui::ghost(draw, origin, stack, at);
            }
        }
        let covered = layout.ghost == layout.out;
        if let Some(result) = &recipe.result
            && (!covered || empty(recipe.cells.len()))
        {
            gui::ghost(draw, origin, result, layout.ghost);
        }
    }
}
