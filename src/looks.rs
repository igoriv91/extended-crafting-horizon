//! What each block's grid makes, looked up again only when the grid changes.
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use mod_api::{Host, ItemStack};

use crate::inventory::alike;
use crate::recipes::{self, Found};

type Place = (String, [i32; 3]);

struct Look {
    edition: u32,
    grid: Vec<Option<ItemStack>>,
    found: Option<Found>,
}

static LOOKS: Mutex<Option<HashMap<Place, Look>>> = Mutex::new(None);

fn with<T>(change: impl FnOnce(&mut HashMap<Place, Look>) -> T) -> T {
    let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    change(looks.get_or_insert_default())
}

fn place(host: &dyn Host, pos: [i32; 3]) -> Place {
    (host.dimension().into(), pos)
}

/// What was found for this grid, or None when it has to be looked up.
pub fn known(host: &dyn Host, pos: [i32; 3], grid: &[Option<ItemStack>]) -> Option<Option<Found>> {
    with(|looks| {
        let look = looks.get(&place(host, pos))?;
        let same = look.edition == recipes::edition()
            && look.grid.len() == grid.len()
            && look
                .grid
                .iter()
                .zip(grid)
                .all(|(a, b)| alike(a.as_ref(), b.as_ref()));
        same.then(|| look.found.clone())
    })
}

pub fn keep(host: &dyn Host, pos: [i32; 3], grid: &[Option<ItemStack>], found: Option<Found>) {
    let look = Look {
        edition: recipes::edition(),
        grid: grid.to_vec(),
        found,
    };
    with(|looks| looks.insert(place(host, pos), look));
}

pub fn clear() {
    with(HashMap::clear);
}
