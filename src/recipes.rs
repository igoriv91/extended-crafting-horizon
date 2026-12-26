//! The mod's own recipes, read from the data packs once per load, and finding the one a grid makes.
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::serde_json::Value;
use mod_api::{Host, Identifier, Ingredient, ItemStack, LevelRef, RecipeInput, ServerHost};

use crate::config::{self, Settings};
use crate::rules;
use crate::singularity::{self, Singularity};

pub const TABLE: &str = "extendedcrafting:table";
pub const COMBINATION: &str = "extendedcrafting:combination";
pub const COMPRESSOR: &str = "extendedcrafting:compressor";
pub const ENDER: &str = "extendedcrafting:ender_crafter";
pub const FLUX: &str = "extendedcrafting:flux_crafter";
/// The recipe types, for the server to send players.
pub const TYPES: [&str; 5] = [TABLE, COMBINATION, COMPRESSOR, ENDER, FLUX];
/// What recipe files name as their `type`, and the recipe type each belongs to.
pub const SERIALIZERS: [(&str, &str); 9] = [
    ("extendedcrafting:shaped_table", TABLE),
    ("extendedcrafting:shapeless_table", TABLE),
    ("extendedcrafting:ultimate_singularity", TABLE),
    (COMBINATION, COMBINATION),
    (COMPRESSOR, COMPRESSOR),
    ("extendedcrafting:shaped_ender_crafter", ENDER),
    ("extendedcrafting:shapeless_ender_crafter", ENDER),
    ("extendedcrafting:shaped_flux_crafter", FLUX),
    ("extendedcrafting:shapeless_flux_crafter", FLUX),
];
const MOST_LOOSE: usize = 81;
const MOST_PEDESTALS: usize = 48;
/// How many of the items an ingredient takes are shown in turn.
const MOST_SHOWN: usize = 12;

/// What a recipe asks for in one place.
#[derive(Clone, Debug)]
pub struct Need {
    kind: NeedKind,
    /// Items that fit, to show players.
    pub shown: Vec<ItemStack>,
}

#[derive(Clone, Debug)]
enum NeedKind {
    Any(Ingredient),
    Exactly(ItemStack),
}

impl Need {
    pub fn exactly(stack: ItemStack) -> Self {
        Self {
            shown: vec![stack.clone()],
            kind: NeedKind::Exactly(stack),
        }
    }

    pub fn read(host: &dyn Host, json: &Value) -> Option<Self> {
        let ingredient = host.recipe_ingredient(&json.to_string()).ok()??;
        let shown = ingredient.order.iter().take(MOST_SHOWN);
        Some(Self {
            shown: shown.filter_map(|id| item(host, id)).collect(),
            kind: NeedKind::Any(ingredient),
        })
    }

    pub fn takes(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        match &self.kind {
            NeedKind::Any(ingredient) => ingredient.test(host, stack),
            NeedKind::Exactly(wanted) => wanted.is_stackable_with(stack),
        }
    }
}

/// One of the item `id`.
pub fn item(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let id = Identifier::parse(id).ok()?;
    Some(ItemStack::of(host.item_key(&id)?))
}

/// A recipe made in a grid.
#[derive(Debug)]
pub struct Craft {
    pub id: String,
    /// The table it asks for, 0 for any it fits in.
    pub tier: usize,
    /// A pattern's width and height; None when the ingredients may lie anywhere.
    pub size: Option<[usize; 2]>,
    /// A pattern's cells row by row, or the loose ingredients.
    pub needs: Vec<Option<Need>>,
    pub result: ItemStack,
    /// Ender Crafter: seconds.
    pub seconds: i32,
    /// Flux Crafter: the FE it takes, and FE/t from each alternator.
    pub power: i32,
    pub rate: i32,
}

impl Craft {
    /// The smallest table with room for it, or the one it asks for.
    pub fn least_tier(&self) -> usize {
        match (self.tier, self.size) {
            (0, Some([width, height])) => rules::tier(width.max(height)),
            (0, None) => (1..=4)
                .find(|&tier| rules::side(tier).pow(2) >= self.needs.len())
                .unwrap_or(4),
            (tier, _) => tier,
        }
    }

    pub fn fits_table(&self, tier: usize) -> bool {
        rules::tier_allows(self.tier, tier) && self.least_tier() <= tier
    }

    fn made_by(&self, host: &dyn Host, n: usize, grid: &[Option<ItemStack>]) -> bool {
        let fits = |need: usize, at: usize| matches!((&self.needs[need], &grid[at]), (Some(need), Some(stack)) if need.takes(host, stack));
        let filled: Vec<bool> = grid.iter().map(Option::is_some).collect();
        if let Some(size) = self.size {
            let wanted: Vec<bool> = self.needs.iter().map(Option::is_some).collect();
            return rules::shaped(n, &filled, size, &wanted, fits);
        }
        let there: Vec<usize> = (0..grid.len()).filter(|&at| filled[at]).collect();
        there.len() == self.needs.len()
            && rules::pairs(there.len(), |thing, need| fits(need, there[thing]))
    }

    /// Where each ingredient goes in an `n` by `n` grid.
    pub fn layout(&self, n: usize) -> Vec<(usize, &Need)> {
        let width = self.size.map_or(n, |[width, _]| width);
        let cells = self.needs.iter().enumerate();
        cells
            .filter_map(|(cell, need)| Some((cell % width + cell / width * n, need.as_ref()?)))
            .filter(|&(at, _)| at < n * n)
            .collect()
    }
}

/// A recipe of the Crafting Core.
#[derive(Debug)]
pub struct Combination {
    pub id: String,
    pub input: Need,
    pub needs: Vec<Need>,
    pub result: ItemStack,
    pub power: i32,
    pub rate: i32,
}

impl Combination {
    pub fn made_by(&self, host: &dyn Host, center: &ItemStack, around: &[ItemStack]) -> bool {
        self.needs.len() == around.len()
            && self.input.takes(host, center)
            && rules::pairs(around.len(), |thing, need| {
                self.needs[need].takes(host, &around[thing])
            })
    }
}

/// A recipe of the Quantum Compressor.
#[derive(Debug)]
pub struct Compression {
    pub id: String,
    pub need: Need,
    pub count: i32,
    pub catalyst: Need,
    pub result: ItemStack,
    pub power: i32,
    pub rate: i32,
}

#[derive(Debug, Default)]
pub struct Book {
    pub tables: Vec<Arc<Craft>>,
    pub ender: Vec<Arc<Craft>>,
    pub flux: Vec<Arc<Craft>>,
    pub combinations: Vec<Arc<Combination>>,
    pub compressions: Vec<Arc<Compression>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Server,
    Client,
}

static BOOKS: Mutex<[Option<Arc<Book>>; 2]> = Mutex::new([None, None]);
/// Counts the books, so that what was found in an old one is looked up again.
static EDITION: AtomicU32 = AtomicU32::new(0);

pub fn forget() {
    *BOOKS.lock().unwrap_or_else(PoisonError::into_inner) = [None, None];
    EDITION.fetch_add(1, Ordering::Relaxed);
}

pub fn edition() -> u32 {
    EDITION.load(Ordering::Relaxed)
}

pub fn book(host: &dyn Host, side: Side) -> Arc<Book> {
    let kept = || BOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(book) = &kept()[side as usize] {
        return book.clone();
    }
    // Not under the lock: the game may call the mod back while it answers.
    let edition = edition();
    let book = Arc::new(Book::read(host));
    if edition == self::edition() {
        kept()[side as usize] = Some(book.clone());
    }
    book
}

fn number(json: &Value, key: &str) -> Option<i32> {
    let number = json.get(key)?.as_i64()?;
    i32::try_from(number.max(0)).ok()
}

impl Book {
    fn read(host: &dyn Host) -> Self {
        let on = config::get();
        let kinds = singularity::available(host);
        let crafts = |kind: &str| {
            let recipes = host.recipes_of_type(kind);
            let mut crafts: Vec<_> = recipes
                .iter()
                .filter_map(|recipe| craft(host, &on, &kinds, &recipe.id, &recipe.json))
                .map(Arc::new)
                .collect();
            // Players' games and the server count them alike.
            crafts.sort_by(|a, b| a.id.cmp(&b.id));
            crafts
        };
        let mut combinations: Vec<_> = host
            .recipes_of_type(COMBINATION)
            .iter()
            .filter_map(|recipe| combination(host, &on, &recipe.id, &recipe.json))
            .map(Arc::new)
            .collect();
        combinations.sort_by(|a, b| a.id.cmp(&b.id));
        let mut compressions: Vec<_> = host
            .recipes_of_type(COMPRESSOR)
            .iter()
            .filter_map(|recipe| compression(host, &on, &recipe.id, &recipe.json))
            .map(Arc::new)
            .collect();
        compressions.sort_by(|a, b| a.id.cmp(&b.id));
        if on.singularity_recipes {
            let made = kinds.iter().filter_map(|kind| pressed(host, &on, kind));
            compressions.extend(made.map(Arc::new));
        }
        Self {
            tables: crafts(TABLE),
            ender: crafts(ENDER),
            flux: crafts(FLUX),
            combinations,
            compressions,
        }
    }
}

fn result(host: &dyn Host, json: &Value) -> Option<ItemStack> {
    host.recipe_result(&json.get("result")?.to_string()).ok()?
}

fn craft(
    host: &dyn Host,
    on: &Settings,
    kinds: &[Singularity],
    id: &str,
    json: &Value,
) -> Option<Craft> {
    if json.get("type")?.as_str()? == "extendedcrafting:ultimate_singularity" {
        return ultimate(host, kinds, id);
    }
    let (size, needs) = if let Some(rows) = json.get("pattern") {
        let rows: Vec<&str> = rows.as_array()?.iter().filter_map(Value::as_str).collect();
        let (size, cells) = pattern(&rows)?;
        let key = json.get("key")?;
        let mut read = HashMap::new();
        for &cell in cells.iter().filter(|&&cell| cell != ' ') {
            if let Entry::Vacant(place) = read.entry(cell) {
                place.insert(Need::read(host, key.get(cell.to_string())?)?);
            }
        }
        let needs = cells.iter().map(|cell| read.get(cell).cloned()).collect();
        (Some(size), needs)
    } else {
        let loose = json.get("ingredients")?.as_array()?;
        if loose.is_empty() || loose.len() > MOST_LOOSE {
            return None;
        }
        let needs = loose.iter().map(|need| Need::read(host, need).map(Some));
        (None, needs.collect::<Option<_>>()?)
    };
    let tier = json.get("tier").and_then(Value::as_u64).unwrap_or(0);
    Some(Craft {
        id: id.into(),
        tier: usize::try_from(tier).ok().filter(|&tier| tier <= 4)?,
        size,
        needs,
        result: result(host, json)?,
        seconds: number(json, "crafting_time")
            .or_else(|| number(json, "craftingTime"))
            .unwrap_or(on.ender_seconds),
        power: number(json, "power_required").unwrap_or(0),
        rate: number(json, "power_rate").unwrap_or(on.flux_rate),
    })
}

/// A recipe of the normal crafting table, when it is a pattern or a list of ingredients.
pub fn normal(host: &dyn Host, id: &str, json: &Value) -> Option<Craft> {
    craft(host, &config::get(), &[], id, json)
}

/// A pattern's size and cells without its empty edges.
fn pattern(rows: &[&str]) -> Option<([usize; 2], Vec<char>)> {
    let rows: Vec<Vec<char>> = rows.iter().map(|row| row.chars().collect()).collect();
    let n = rows.iter().map(Vec::len).max()?.max(rows.len());
    if n > 9 {
        return None;
    }
    let cell = |x: usize, y: usize| {
        let row = rows.get(y).and_then(|row| row.get(x));
        row.copied().unwrap_or(' ')
    };
    let filled: Vec<bool> = (0..n * n).map(|at| cell(at % n, at / n) != ' ').collect();
    let [left, top, width, height] = rules::bounds(n, &filled)?;
    let cells = (0..width * height).map(|at| cell(left + at % width, top + at / width));
    Some(([width, height], cells.collect()))
}

/// Every singularity there is, in any order.
fn ultimate(host: &dyn Host, kinds: &[Singularity], id: &str) -> Option<Craft> {
    let kinds = kinds.iter().filter(|kind| kind.in_ultimate);
    let needs: Vec<_> = kinds
        .filter_map(|kind| kind.stack(host))
        .map(|stack| Some(Need::exactly(stack)))
        .collect();
    if needs.is_empty() || needs.len() > MOST_LOOSE {
        return None;
    }
    Some(Craft {
        id: id.into(),
        tier: 4,
        size: None,
        needs,
        result: item(host, "extendedcrafting:ultimate_singularity")?,
        seconds: 0,
        power: 0,
        rate: 0,
    })
}

fn combination(host: &dyn Host, on: &Settings, id: &str, json: &Value) -> Option<Combination> {
    let needs = json.get("ingredients")?.as_array()?;
    if needs.is_empty() || needs.len() > MOST_PEDESTALS {
        return None;
    }
    let needs = needs.iter().map(|need| Need::read(host, need));
    Some(Combination {
        id: id.into(),
        input: Need::read(host, json.get("input")?)?,
        needs: needs.collect::<Option<_>>()?,
        result: result(host, json)?,
        power: number(json, "power_cost")?,
        rate: number(json, "power_rate").unwrap_or(on.core_rate),
    })
}

fn compression(host: &dyn Host, on: &Settings, id: &str, json: &Value) -> Option<Compression> {
    let sized = json.get("ingredient")?;
    Some(Compression {
        id: id.into(),
        need: Need::read(host, sized.get("ingredient").unwrap_or(sized))?,
        count: number(sized, "count").unwrap_or(1).max(1),
        catalyst: Need::read(host, json.get("catalyst")?)?,
        result: result(host, json)?,
        power: number(json, "power_cost")?,
        rate: number(json, "power_rate").unwrap_or(on.compressor_rate),
    })
}

/// The recipe a kind of singularity has without a file of its own.
fn pressed(host: &dyn Host, on: &Settings, kind: &Singularity) -> Option<Compression> {
    Some(Compression {
        id: format!("{}_singularity", kind.id),
        need: Need::read(host, &kind.ingredient.parse().ok()?)?,
        count: kind.count.unwrap_or(on.singularity_count).max(1),
        catalyst: Need::exactly(item(host, &on.singularity_catalyst)?),
        result: kind.stack(host)?,
        power: on.singularity_power,
        rate: on.compressor_rate,
    })
}

/// What a grid makes.
#[derive(Clone, Debug)]
pub enum Found {
    Ours(Arc<Craft>),
    /// A recipe of the normal crafting table, with what it leaves in each slot.
    Normal {
        result: ItemStack,
        left: Vec<Option<ItemStack>>,
    },
}

impl Found {
    pub fn result(&self) -> &ItemStack {
        match self {
            Self::Ours(craft) => &craft.result,
            Self::Normal { result, .. } => result,
        }
    }
}

/// The table recipe a grid makes, or for the basic table a normal one.
pub fn table(
    host: &mut dyn ServerHost,
    level: LevelRef,
    tier: usize,
    grid: &[Option<ItemStack>],
) -> Option<Found> {
    let book = book(host, Side::Server);
    let n = rules::side(tier);
    let ours = book
        .tables
        .iter()
        .find(|craft| craft.fits_table(tier) && craft.made_by(host, n, grid));
    if let Some(craft) = ours {
        return Some(Found::Ours(craft.clone()));
    }
    if tier != 1 || !config::get().vanilla_recipes || grid.iter().all(Option::is_none) {
        return None;
    }
    let input = RecipeInput::Crafting {
        width: 3,
        height: 3,
        slots: grid.to_vec(),
    };
    let kind = Identifier::parse("minecraft:crafting").ok()?;
    let found = level.recipe_for(host, &kind, &input).ok()??;
    Some(Found::Normal {
        result: found.output,
        left: found.remainders,
    })
}

/// The recipe of `crafts` a 3 by 3 grid makes.
pub fn crafter(
    host: &dyn Host,
    crafts: &[Arc<Craft>],
    grid: &[Option<ItemStack>],
) -> Option<Arc<Craft>> {
    let made = crafts.iter().find(|craft| craft.made_by(host, 3, grid));
    made.cloned()
}

/// Uses up one of each stack in the grid. What crafting leaves takes the emptied places; what has
/// no place is given back.
pub fn use_up(
    host: &dyn Host,
    grid: &mut [Option<ItemStack>],
    normal: Option<&[Option<ItemStack>]>,
) -> Vec<ItemStack> {
    let mut over = Vec::new();
    for (at, slot) in grid.iter_mut().enumerate() {
        let Some(stack) = slot.take() else {
            continue;
        };
        let left = match normal {
            Some(left) => left.get(at).cloned().flatten(),
            None => host.item_crafting_remainder(&stack),
        };
        *slot = stack.shrink(1);
        if let Some(left) = left {
            if slot.is_none() {
                *slot = Some(left);
            } else {
                over.push(left);
            }
        }
    }
    over
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_lose_their_empty_edges() {
        let (size, cells) = pattern(&["     ", "  ab ", "  c  "]).unwrap();
        assert_eq!(size, [2, 2]);
        assert_eq!(cells, ['a', 'b', 'c', ' ']);
        assert!(pattern(&["   "]).is_none());
        assert!(pattern(&["aaaaaaaaaa"]).is_none());
    }

    #[test]
    fn every_serializer_belongs_to_a_type() {
        for (_, kind) in SERIALIZERS {
            assert!(TYPES.contains(&kind));
        }
    }

    #[test]
    fn numbers_stay_in_range() {
        let json: Value = r#"{"a": -5, "b": 99999999999, "c": 7, "d": "x"}"#.parse().unwrap();
        let read = ["a", "b", "c", "d", "e"].map(|key| number(&json, key));
        assert_eq!(read, [Some(0), None, Some(7), None, None]);
    }

    #[test]
    fn a_grid_makes_a_recipe_wherever_it_lies() {
        use crate::fill::testing::{craft, host, some};
        let host = host();
        let torch = craft(&host, Some([1, 2]), &["coal", "stick"]);
        let mut grid = vec![None; 25];
        (grid[13], grid[18]) = (some(&host, "coal", 3), some(&host, "stick", 1));
        assert!(torch.made_by(&host, 5, &grid));
        grid[0] = some(&host, "coal", 1);
        assert!(!torch.made_by(&host, 5, &grid));
        let loose = craft(&host, None, &["stick", "coal", "coal"]);
        assert!(loose.made_by(&host, 5, &grid));
        grid[0] = None;
        assert!(!loose.made_by(&host, 5, &grid));
    }

    #[test]
    fn a_combination_needs_exactly_its_items() {
        use crate::fill::testing::{host, some};
        let host = host();
        let need = |id: &str| Need::exactly(some(&host, id, 1).unwrap());
        let recipe = Combination {
            id: "test:star".into(),
            input: need("nether_star"),
            needs: vec![need("coal"), need("stick")],
            result: some(&host, "torch", 1).unwrap(),
            power: 1,
            rate: 1,
        };
        let [star, coal, stick] =
            ["nether_star", "coal", "stick"].map(|id| some(&host, id, 1).unwrap());
        assert!(recipe.made_by(&host, &star, &[stick.clone(), coal.clone()]));
        assert!(!recipe.made_by(&host, &coal, &[stick.clone(), coal.clone()]));
        assert!(!recipe.made_by(&host, &star, std::slice::from_ref(&stick)));
        assert!(!recipe.made_by(&host, &star, &[stick.clone(), coal, stick]));
    }

    #[test]
    fn recipes_go_to_the_table_they_fit() {
        use crate::fill::testing::{craft, host};
        let host = host();
        let small = craft(&host, Some([1, 2]), &["coal", "stick"]);
        assert!((1..=4).all(|tier| small.fits_table(tier)));
        let loose = craft(&host, None, &["coal"; 26]);
        assert_eq!(loose.least_tier(), 3);
        assert!(!loose.fits_table(2) && loose.fits_table(4));
        let mut only = craft(&host, Some([1, 2]), &["coal", "stick"]);
        only.tier = 2;
        assert_eq!(
            [1, 2, 3].map(|tier| only.fits_table(tier)),
            [false, true, false]
        );
    }
}
