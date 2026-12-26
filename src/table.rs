//! The crafting tables a player works at: 3x3, 5x5, 7x7 and 9x9.
//!
//! What the grid makes is shown, but is no item in a slot: pressing it is a menu button, and the
//! server finds the recipe again before it uses anything up. So nothing can be taken twice, and
//! nothing but the ingredients drops when the block breaks.
use mod_api::serde_json::Value;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, ClientHost, Host, HostTransaction, ItemStack,
    MenuButtonEvent, MenuPart, MenuTransferEvent, ModContainer, RecipeTransferResult, Registrar,
    Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
};

use crate::fill::fill;
use crate::gui::{self, button};
use crate::inventory::{Pockets, combines, give, put, store};
use crate::nbt::{self, Compound, field};
use crate::panel::{self, Panel};
use crate::recipes::{self, Craft, Found, Side, book};
use crate::{looks, rules};

/// Saved: what the grid makes, for clients to show.
const PREVIEW: &str = "Preview";
/// The most crafts one press makes.
const MOST_AT_ONCE: u32 = 64;

pub struct Table {
    pub tier: usize,
    pub name: &'static str,
    pub size: [f32; 2],
    pub grid: [f32; 2],
    pub out: [f32; 2],
    pub inventory: [f32; 2],
}

pub const TABLES: [Table; 4] = [
    Table {
        tier: 1,
        name: "basic_table",
        size: [176.0, 170.0],
        grid: [32.0, 18.0],
        out: [124.0, 36.0],
        inventory: [8.0, 88.0],
    },
    Table {
        tier: 2,
        name: "advanced_table",
        size: [176.0, 206.0],
        grid: [14.0, 18.0],
        out: [142.0, 53.0],
        inventory: [8.0, 124.0],
    },
    Table {
        tier: 3,
        name: "elite_table",
        size: [200.0, 242.0],
        grid: [8.0, 18.0],
        out: [172.0, 71.0],
        inventory: [20.0, 160.0],
    },
    Table {
        tier: 4,
        name: "ultimate_table",
        size: [234.0, 278.0],
        grid: [8.0, 18.0],
        out: [206.0, 89.0],
        inventory: [39.0, 196.0],
    },
];

pub fn register(r: &mut dyn Registrar) {
    for table in TABLES {
        let (name, tier) = (table.name, table.tier);
        let slots: Vec<usize> = (0..rules::side(tier).pow(2)).collect();
        let block = r.block_key(&crate::id(name));
        let kind = r.block_entity_type(name).blocks(&[name]).build();
        r.block_entity_part(&kind, table)
            .expect("a table is this mod's block entity type");
        r.menu_part(&crate::id(name), Transfer { tier });
        r.block_container(
            &block,
            ModContainer {
                slots: slots.len(),
                faces: std::array::from_fn(|_| slots.clone()),
                inputs: slots.clone(),
                outputs: slots,
                menu: Some(crate::id(name)),
            },
        );
    }
}

/// The recipes a table's list shows, with their numbers in the book.
fn listed(crafts: &[std::sync::Arc<Craft>], tier: usize) -> Vec<(usize, &Craft)> {
    let numbered = crafts.iter().map(AsRef::as_ref).enumerate();
    numbered
        .filter(|(_, craft)| craft.fits_table(tier))
        .collect()
}

impl Table {
    fn find(
        &self,
        host: &mut dyn ServerHost,
        pos: [i32; 3],
        grid: &[Option<ItemStack>],
    ) -> Option<Found> {
        if let Some(known) = looks::known(host, pos, grid) {
            return known;
        }
        let level = host.level(host.dimension())?;
        let found = recipes::table(host, level, self.tier, grid);
        looks::keep(host, pos, grid, found.clone());
        found
    }

    /// Makes what the grid makes, once onto the cursor or as often as fits in the inventory.
    fn take(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, all: bool) {
        let pos = event.context.pos;
        let Some(player) = host.player(event.context.player) else {
            return;
        };
        let mut grid = event.entity.items.clone();
        let Some(first) = self.find(host, pos, &grid) else {
            return;
        };
        let wanted = first.result().clone();
        let mut over = Vec::new();
        let mut make = |host: &mut dyn ServerHost, grid: &mut Vec<_>, found: &Found| {
            let normal = match found {
                Found::Normal { left, .. } => Some(left.as_slice()),
                Found::Ours(_) => None,
            };
            over.extend(recipes::use_up(host, grid, normal));
        };
        if !all {
            if !combines(host, event.carried.as_ref(), &wanted) {
                return;
            }
            make(host, &mut grid, &first);
            put(event.carried, wanted);
            event.entity.items = grid;
        } else {
            let Some(mut pockets) = Pockets::of(host, player) else {
                return;
            };
            let mut found = Some(first);
            for _ in 0..MOST_AT_ONCE {
                let Some(next) = found.filter(|next| *next.result() == wanted) else {
                    break;
                };
                let mut slots = pockets.slots.clone();
                if store(host, &mut slots, wanted.clone()).is_some() {
                    break;
                }
                pockets.slots = slots;
                make(host, &mut grid, &next);
                found = self.find(host, pos, &grid);
            }
            event.entity.items = grid;
            pockets.hand_back(host);
        }
        give(host, Some(player), pos, over);
        self.refresh(
            host,
            pos,
            &event.entity.items.clone(),
            &mut event.entity.nbt,
        );
    }

    /// Brings the shown result up to date. Whether it changed.
    fn refresh(
        &self,
        host: &mut dyn ServerHost,
        pos: [i32; 3],
        grid: &[Option<ItemStack>],
        saved: &mut Compound,
    ) -> bool {
        let found = self.find(host, pos, grid);
        let shown = nbt::save(host, found.as_ref().map(Found::result));
        if field(saved, PREVIEW) == Some(&shown) {
            return false;
        }
        saved.insert(PREVIEW.into(), shown);
        host.block_entity_sync(pos);
        true
    }

    fn preview(host: &dyn ClientHost) -> Option<ItemStack> {
        nbt::load(host, field(&gui::open_block(host)?, PREVIEW))
    }

    fn panel(&self, count: usize) -> Panel<'static> {
        Panel {
            screen: self.name,
            size: self.size,
            count,
        }
    }
}

/// Lays out recipe `number` of `crafts`, for a press on the list.
pub fn lay_out(
    host: &mut dyn ServerHost,
    event: &mut MenuButtonEvent<'_>,
    crafts: &[std::sync::Arc<Craft>],
    n: usize,
) {
    let id = event.context.id;
    let (number, sets) = if id >= button::FILL_ALL {
        (id - button::FILL_ALL, 64)
    } else {
        (id - button::FILL, 1)
    };
    let craft = usize::try_from(number).ok().and_then(|at| crafts.get(at));
    let player = host.player(event.context.player);
    let (Some(craft), Some(player)) = (craft, player) else {
        return;
    };
    let fits = craft
        .size
        .map_or(craft.needs.len() <= n * n, |size| size[0].max(size[1]) <= n);
    let Some(mut pockets) = Pockets::of(host, player).filter(|_| fits) else {
        return;
    };
    let grid = &event.entity.items[..n * n];
    if let Some((grid, slots)) = fill(host, craft, n, grid, &pockets.slots, sets) {
        event.entity.items.splice(..n * n, grid);
        pockets.slots = slots;
        pockets.hand_back(host);
    }
}

#[mod_api::horizon_part]
impl BlockPart for Table {}

#[mod_api::horizon_part]
impl BlockEntityPart for Table {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        if looks::known(host, event.pos, &event.entity.items).is_some() {
            return;
        }
        let grid = event.entity.items.clone();
        if self.refresh(host, event.pos, &grid, &mut event.entity.nbt) {
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(nbt::only(&event.entity.nbt, &[PREVIEW]))
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        match event.context.id {
            button::TAKE => self.take(host, event, false),
            button::TAKE_ALL => self.take(host, event, true),
            button::FILL.. => {
                let crafts = &book(host, Side::Server).tables;
                lay_out(host, event, crafts, rules::side(self.tier));
            }
            _ => {}
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: self.size[0],
            height: self.size[1],
            slots: gui::grid(rules::side(self.tier), self.grid)
                .map(Some)
                .collect(),
            inventory_x: self.inventory[0],
            inventory_y: self.inventory[1],
            own_labels: true,
            own_background: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let (origin, n) = (event.origin, rules::side(self.tier));
        let title = (self.name, Some(self.grid[0]));
        let left = self.inventory[0];
        gui::background(host, event.draw, origin, self.name, self.size, title, left);
        if let Some(result) = Self::preview(host) {
            gui::item(event.draw, origin, &result, self.out);
        }
        let book = book(host, Side::Client);
        let crafts = listed(&book.tables, self.tier);
        if let Some(craft) = panel::chosen(self.name, &crafts) {
            panel::ghosts(host, event.draw, origin, craft, n, self.grid);
        }
        let result = |nth: usize| &crafts[nth].1.result;
        self.panel(crafts.len()).draw(event.draw, origin, result);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if gui::over(event.at, self.out, [16.0; 2]) {
            event
                .lines
                .extend(Self::preview(host).map(|result| host.hover_name(&result)));
            return;
        }
        let book = book(host, Side::Client);
        let crafts = listed(&book.tables, self.tier);
        if let Some(nth) = self.panel(crafts.len()).hovered(event.at) {
            event.lines.extend(craft_lines(host, crafts[nth].1, vec![]));
        }
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if gui::over(event.at, self.out, [16.0; 2]) {
            let all = host.modifiers().shift();
            return Some(if all { button::TAKE_ALL } else { button::TAKE });
        }
        let book = book(host, Side::Client);
        let crafts = listed(&book.tables, self.tier);
        let panel = self.panel(crafts.len());
        panel::choose(host, &panel, &crafts, event.at, event.right)
    }
}

/// A grid recipe, for a tooltip.
pub fn craft_lines(host: &dyn ClientHost, craft: &Craft, more: Vec<String>) -> Vec<String> {
    let needs = craft.needs.iter().flatten().map(|need| (need, 1));
    panel::describe(host, &craft.result, needs, more)
}

/// JEI's "+" on normal crafting recipes, for the basic table.
struct Transfer {
    tier: usize,
}

#[mod_api::horizon_part]
impl MenuPart for Transfer {
    fn menu_transfer(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuTransferEvent<'_>,
    ) -> Option<RecipeTransferResult> {
        if self.tier != 1 {
            return None;
        }
        let normal = host.recipes_of_type("minecraft:crafting");
        let recipe = normal.iter().find(|recipe| recipe.id == event.recipe)?;
        let craft = recipes::normal(host, &recipe.id, &recipe.json as &Value)?;
        let level = host.level(host.dimension())?;
        let table = host.block_entity(level, event.pos?)?;
        let mut pockets = Pockets::of(host, host.player(event.player)?)?;
        let grid: Vec<_> = (0..9)
            .map(|slot| table.item_slot(host, slot).ok())
            .collect::<Option<_>>()?;
        let sets = if event.max { 64 } else { 1 };
        let Some((grid, slots)) = fill(host, &craft, 3, &grid, &pockets.slots, sets) else {
            return Some(RecipeTransferResult::Missing);
        };
        if !event.dry_run {
            let put = host.transaction(|host, tx| {
                for (slot, stack) in (0..).zip(grid) {
                    table.set_item_slot(host, tx, slot, stack).map_err(drop)?;
                }
                Ok::<_, ()>(())
            });
            put.ok()?;
            pockets.slots = slots;
            pockets.hand_back(host);
            let _ = table.set_changed(host);
        }
        Some(RecipeTransferResult::Moves)
    }
}
