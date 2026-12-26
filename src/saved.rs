//! The three recipes a machine remembers, to fill its grid by itself.
use std::sync::{Mutex, PoisonError};

use mod_api::{Host, ItemStack};

use crate::nbt::{self, Compound, Tag, field, list};

pub const RECIPES: &str = "Recipes";
pub const SELECTED: &str = "Selected";
pub const COUNT: usize = 3;
pub const NONE: i32 = -1;

/// One remembered recipe: what goes in each cell, and what it makes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub cells: Vec<Option<ItemStack>>,
    pub result: Option<ItemStack>,
}

impl Saved {
    pub fn of(grid: &[Option<ItemStack>], result: Option<ItemStack>) -> Self {
        let one = |stack: &ItemStack| stack.clone().split(1).taken;
        Self {
            cells: grid
                .iter()
                .map(|slot| slot.as_ref().and_then(one))
                .collect(),
            result,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(Option::is_none)
    }

    fn write(&self, host: &dyn Host) -> Tag {
        let cells = self.cells.iter().enumerate();
        let cells = cells.filter_map(|(at, stack)| {
            Some(Tag::Compound(Compound::from([
                ("Slot".into(), Tag::Int(i32::try_from(at).ok()?)),
                ("Item".into(), nbt::save(host, Some(stack.as_ref()?))),
            ])))
        });
        Tag::Compound(Compound::from([
            ("Items".into(), Tag::List(cells.collect())),
            ("Result".into(), nbt::save(host, self.result.as_ref())),
        ]))
    }

    fn read(host: &dyn Host, tag: Option<&Tag>, cells: usize) -> Self {
        let mut saved = Self {
            cells: vec![None; cells],
            result: None,
        };
        let Some(Tag::Compound(recipe)) = tag else {
            return saved;
        };
        for entry in list(recipe, "Items") {
            let Tag::Compound(entry) = entry else {
                continue;
            };
            let slot = usize::try_from(nbt::int_or(entry, "Slot", -1));
            if let Some(cell) = slot.ok().and_then(|slot| saved.cells.get_mut(slot)) {
                *cell = nbt::load(host, field(entry, "Item"));
            }
        }
        saved.result = nbt::load(host, field(recipe, "Result"));
        saved
    }
}

pub fn selected(machine: &Compound) -> Option<usize> {
    let nth = usize::try_from(nbt::int_or(machine, SELECTED, NONE)).ok()?;
    (nth < COUNT).then_some(nth)
}

/// Selects a recipe, or none when it was selected already.
pub fn select(machine: &mut Compound, nth: usize) {
    let now = if selected(machine) == Some(nth) {
        NONE
    } else {
        nth as i32
    };
    nbt::set(machine, SELECTED, now);
}

pub fn write(host: &dyn Host, machine: &mut Compound, nth: usize, saved: &Saved) {
    let mut recipes = list(machine, RECIPES).to_vec();
    recipes.resize(COUNT, Tag::Compound(Compound::new()));
    if let Some(recipe) = recipes.get_mut(nth) {
        *recipe = saved.write(host);
    }
    machine.insert(RECIPES.into(), Tag::List(recipes));
}

/// The last recipes read, as reading one takes a while and machines ask every tick.
static READ: Mutex<Vec<(Tag, Saved)>> = Mutex::new(Vec::new());
const MOST_READ: usize = 64;

pub fn read(host: &dyn Host, machine: &Compound, nth: usize, cells: usize) -> Saved {
    let Some(tag) = list(machine, RECIPES).get(nth) else {
        return Saved::read(host, None, cells);
    };
    let known = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    let found = known()
        .iter()
        .find(|(other, saved)| saved.cells.len() == cells && other == tag)
        .map(|(_, saved)| saved.clone());
    found.unwrap_or_else(|| {
        let saved = Saved::read(host, Some(tag), cells);
        let mut known = known();
        if known.len() >= MOST_READ {
            known.remove(0);
        }
        known.push((tag.clone(), saved.clone()));
        saved
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_press_lets_go() {
        let mut machine = Compound::new();
        assert_eq!(selected(&machine), None);
        select(&mut machine, 2);
        assert_eq!(selected(&machine), Some(2));
        select(&mut machine, 0);
        assert_eq!(selected(&machine), Some(0));
        select(&mut machine, 0);
        assert_eq!(selected(&machine), None);
        nbt::set(&mut machine, SELECTED, 9);
        assert_eq!(selected(&machine), None);
    }
}
