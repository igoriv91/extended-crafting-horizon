//! Laying out a recipe's ingredients from the player's inventory, for the recipe list and for "+".
use mod_api::{Host, ItemStack};

use crate::inventory::{most, store};
use crate::recipes::Craft;

type Slots = Vec<Option<ItemStack>>;

/// What the grid and the inventory hold after laying out `craft` in an `n` by `n` grid, `sets`
/// times when there is enough. None when something is missing, or the grid can't be cleared.
pub fn fill(
    host: &dyn Host,
    craft: &Craft,
    n: usize,
    grid: &[Option<ItemStack>],
    pockets: &[Option<ItemStack>],
    sets: u32,
) -> Option<(Slots, Slots)> {
    let mut pockets = pockets.to_vec();
    for stack in grid.iter().flatten() {
        if store(host, &mut pockets, stack.clone()).is_some() {
            return None;
        }
    }
    let layout = craft.layout(n);
    let mut grid = vec![None; grid.len()];
    for set in 0..sets.max(1) {
        let (mut next, mut left) = (grid.clone(), pockets.clone());
        for &(at, need) in &layout {
            let cell: &mut Option<ItemStack> = next.get_mut(at)?;
            let fits = |stack: &ItemStack| match cell.as_ref() {
                Some(there) => there.is_stackable_with(stack) && there.count() < most(host, stack),
                None => need.takes(host, stack),
            };
            let from = left.iter().position(|slot| slot.as_ref().is_some_and(fits));
            let Some(from) = from else {
                return (set > 0).then_some((grid, pockets));
            };
            let split = left[from].take()?.split(1);
            left[from] = split.remainder;
            crate::inventory::put(cell, split.taken?);
        }
        (grid, pockets) = (next, left);
    }
    Some((grid, pockets))
}

/// Stacks for tests that need the game's rules about them.
#[cfg(test)]
pub mod testing {
    use mod_api::testing::FakeHost;
    use mod_api::{Identifier, ItemStack, Tag};

    use crate::recipes::{Craft, Need, item};

    pub const ITEMS: [&str; 5] = [
        "minecraft:stick",
        "minecraft:coal",
        "minecraft:torch",
        "minecraft:diamond_pickaxe",
        "minecraft:nether_star",
    ];

    pub fn host() -> FakeHost {
        let mut host = FakeHost::new();
        for id in ITEMS {
            let most = if id.ends_with("pickaxe") { 1 } else { 64 };
            let most = Tag::Int(most);
            host.registries
                .item_component(id, "minecraft:max_stack_size", most);
        }
        let ids = ITEMS.map(|id| Identifier::parse(id).unwrap());
        host.registries.resolve_items(ids).unwrap();
        host
    }

    pub fn some(host: &FakeHost, id: &str, count: u32) -> Option<ItemStack> {
        let mut stack = item(host, &format!("minecraft:{id}")).unwrap();
        stack.set_count(count).unwrap();
        Some(stack)
    }

    pub fn craft(host: &FakeHost, size: Option<[usize; 2]>, needs: &[&str]) -> Craft {
        let need = |id: &&str| some(host, id, 1).map(Need::exactly);
        Craft {
            id: "test:torch".into(),
            tier: 0,
            size,
            needs: needs.iter().map(need).collect(),
            result: some(host, "torch", 4).unwrap(),
            seconds: 1,
            power: 0,
            rate: 0,
        }
    }

    pub fn counts(slots: &[Option<ItemStack>]) -> Vec<u32> {
        let counts = slots.iter();
        counts
            .map(|slot| slot.as_ref().map_or(0, ItemStack::count))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{counts, craft, host, some};
    use super::*;

    #[test]
    fn it_lays_out_one_set_or_as_many_as_there_are() {
        let host = host();
        let torch = craft(&host, Some([1, 2]), &["coal", "stick"]);
        let grid = vec![None; 9];
        let pockets = [some(&host, "stick", 5), some(&host, "coal", 3), None];
        let (laid, left) = fill(&host, &torch, 3, &grid, &pockets, 1).unwrap();
        assert_eq!(counts(&laid), [1, 0, 0, 1, 0, 0, 0, 0, 0]);
        assert_eq!(counts(&left), [4, 2, 0]);
        let (laid, left) = fill(&host, &torch, 3, &grid, &pockets, 64).unwrap();
        assert_eq!(counts(&laid), [3, 0, 0, 3, 0, 0, 0, 0, 0]);
        assert_eq!(counts(&left), [2, 0, 0]);
    }

    #[test]
    fn nothing_moves_when_something_is_missing_or_in_the_way() {
        let host = host();
        let torch = craft(&host, Some([1, 2]), &["coal", "stick"]);
        let mut grid = vec![None; 9];
        let pockets = [some(&host, "stick", 5)];
        assert!(fill(&host, &torch, 3, &grid, &pockets, 1).is_none());
        // The grid's own items go back first, and may be what the recipe needs.
        grid[8] = some(&host, "coal", 1);
        let pockets = [some(&host, "stick", 5), None];
        assert!(fill(&host, &torch, 3, &grid, &pockets, 1).is_some());
        let full = [some(&host, "stick", 64)];
        assert!(fill(&host, &torch, 3, &grid, &full, 1).is_none());
    }

    #[test]
    fn nothing_appears_or_vanishes() {
        let host = host();
        let torch = craft(&host, None, &["coal", "stick", "stick"]);
        let mut grid = vec![None; 9];
        grid[4] = some(&host, "stick", 7);
        let pockets = [some(&host, "coal", 9), some(&host, "stick", 60), None, None];
        let before: u32 = counts(&grid).iter().chain(&counts(&pockets)).sum();
        for sets in [1, 2, 64] {
            let (laid, left) = fill(&host, &torch, 3, &grid, &pockets, sets).unwrap();
            let after: u32 = counts(&laid).iter().chain(&counts(&left)).sum();
            assert_eq!(after, before);
        }
    }
}
