//! Moving items between slots, and a player's pockets.
use mod_api::{Host, ItemStack, PlayerRef, ServerHost};

/// The main inventory with the hotbar.
const POCKETS: usize = 36;

pub fn most(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64).max(1)
}

pub fn alike(a: Option<&ItemStack>, b: Option<&ItemStack>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.is_stackable_with(b),
        (None, None) => true,
        _ => false,
    }
}

/// Whether all of `more` fits on what is in the slot.
pub fn combines(host: &dyn Host, slot: Option<&ItemStack>, more: &ItemStack) -> bool {
    slot.is_none_or(|there| {
        there.is_stackable_with(more) && there.count() + more.count() <= most(host, more)
    })
}

/// Puts `more` in the slot; ask [`combines`] first.
pub fn put(slot: &mut Option<ItemStack>, more: ItemStack) {
    match slot {
        Some(there) => {
            let _ = there.grow(more.count());
        }
        None => *slot = Some(more),
    }
}

/// Puts `stack` in the slots, on alike stacks first. What didn't fit comes back.
pub fn store(
    host: &dyn Host,
    slots: &mut [Option<ItemStack>],
    stack: ItemStack,
) -> Option<ItemStack> {
    let most = most(host, &stack);
    let mut rest = Some(stack);
    for onto_others in [true, false] {
        for slot in slots.iter_mut() {
            let stack = rest.take()?;
            let there = slot.as_ref().map_or(0, ItemStack::count);
            let open = match slot {
                Some(other) => onto_others && other.is_stackable_with(&stack),
                None => !onto_others,
            };
            if !open || there >= most {
                rest = Some(stack);
                continue;
            }
            let split = stack.split(most - there);
            if let Some(taken) = split.taken {
                put(slot, taken);
            }
            rest = split.remainder;
        }
    }
    rest
}

/// A copy of a player's main inventory, to change and hand back.
pub struct Pockets {
    player: PlayerRef,
    before: Vec<Option<ItemStack>>,
    pub slots: Vec<Option<ItemStack>>,
}

impl Pockets {
    pub fn of(host: &dyn Host, player: PlayerRef) -> Option<Self> {
        let mut slots = vec![None; POCKETS];
        for (at, stack) in player.inventory_slots(host)? {
            if let Some(slot) = slots.get_mut(at as usize) {
                *slot = Some(stack);
            }
        }
        Some(Self {
            player,
            before: slots.clone(),
            slots,
        })
    }

    pub fn hand_back(self, host: &mut dyn ServerHost) {
        let changed = self.before.into_iter().zip(self.slots).enumerate();
        for (at, (before, now)) in changed {
            if before != now {
                let _ = self.player.set_inventory_slot(host, at as u32, now);
            }
        }
    }
}

/// Gives the player what is left over, or drops it above the block when there is none.
pub fn give(
    host: &mut dyn ServerHost,
    player: Option<PlayerRef>,
    pos: [i32; 3],
    stacks: Vec<ItemStack>,
) {
    for stack in stacks {
        if let Some(player) = player {
            let _ = player.give_stack(host, stack);
        } else if let Some(level) = host.level(host.dimension()) {
            let [x, y, z] = pos.map(f64::from);
            let _ = level.spawn_item(host, x + 0.5, y + 1.1, z + 0.5, stack, 10);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::testing::{counts, host, some};

    #[test]
    fn stacks_top_up_before_they_take_a_new_slot() {
        let host = host();
        let mut slots = [None, some(&host, "coal", 60), some(&host, "stick", 1)];
        let rest = store(&host, &mut slots, some(&host, "coal", 10).unwrap());
        assert_eq!((rest, counts(&slots)), (None, vec![6, 64, 1]));
        let rest = store(&host, &mut slots, some(&host, "stick", 64).unwrap());
        assert_eq!(rest.map(|rest| rest.count()), Some(1));
    }

    #[test]
    fn a_result_needs_room_for_all_of_it() {
        let host = host();
        let four = some(&host, "torch", 4).unwrap();
        assert!(combines(&host, None, &four));
        assert!(combines(&host, some(&host, "torch", 60).as_ref(), &four));
        assert!(!combines(&host, some(&host, "torch", 61).as_ref(), &four));
        assert!(!combines(&host, some(&host, "coal", 1).as_ref(), &four));
        let tool = some(&host, "diamond_pickaxe", 1).unwrap();
        assert!(!combines(&host, Some(&tool), &tool));
    }
}
