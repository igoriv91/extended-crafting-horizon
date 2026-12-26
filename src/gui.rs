//! Drawing on the screens: the original's sheets, energy bars and labels.
use std::sync::{Mutex, PoisonError};

use mod_api::{ClientHost, DrawContext, ItemStack};

use crate::nbt::Compound;
use crate::rules::{bar, grouped};

/// Where the mouse was when a screen was last drawn; drawing hooks aren't told.
static MOUSE: Mutex<[f32; 2]> = Mutex::new([-1.0; 2]);

pub fn point(mouse: [f32; 2]) {
    *MOUSE.lock().unwrap_or_else(PoisonError::into_inner) = mouse;
}

/// The mouse on a screen whose corner is at `origin`.
pub fn mouse(origin: [f32; 2]) -> [f32; 2] {
    let [x, y] = *MOUSE.lock().unwrap_or_else(PoisonError::into_inner);
    [x - origin[0], y - origin[1]]
}

pub const LABEL: u32 = 0xFF40_4040;
const WHITE: u32 = 0xFFFF_FFFF;
const GHOST: u32 = 0x60FF_FFFF;
/// The size of an energy bar.
const ENERGY: [f32; 2] = [14.0, 78.0];

/// Menu buttons, as the server hears them.
pub mod button {
    pub const TAKE: i32 = 1;
    pub const TAKE_ALL: i32 = 2;
    pub const RUN: i32 = 3;
    pub const SELECT: i32 = 10;
    pub const KEEP: i32 = 20;
    pub const EJECT: i32 = 30;
    pub const LIMIT: i32 = 31;
    /// A press the server has nothing to do for.
    pub const NOTHING: i32 = 99;
    pub const FILL: i32 = 100;
    pub const FILL_ALL: i32 = 20_000;
}

/// Whether `at` is on the box at `place` of `size`.
pub fn over(at: [f32; 2], place: [f32; 2], size: [f32; 2]) -> bool {
    (0..2).all(|axis| (0.0..size[axis]).contains(&(at[axis] - place[axis])))
}

/// Part `from` (x, y, width, height) of a sheet, at `at` on the screen.
pub fn blit(
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    sheet: &str,
    from: [f32; 4],
    at: [f32; 2],
) {
    let [_, _, width, height] = from;
    if width > 0.0 && height > 0.0 {
        let to = [origin[0] + at[0], origin[1] + at[1], width, height];
        draw.sprite(&format!("extendedcrafting:{sheet}"), from, to, None);
    }
}

pub fn label(draw: &mut dyn DrawContext, origin: [f32; 2], text: &str, at: [f32; 2]) {
    draw.text(text, [origin[0] + at[0], origin[1] + at[1]], LABEL, false);
}

/// The background with the title at `title`, or in the middle, and the inventory's name.
pub fn background(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    sheet: &str,
    size: [f32; 2],
    title: (&str, Option<f32>),
    inventory: f32,
) {
    blit(draw, origin, sheet, [0.0, 0.0, size[0], size[1]], [0.0; 2]);
    let name = tr(host, &format!("container.extendedcrafting.{}", title.0));
    let middle = (size[0] - draw.text_width(&name)) / 2.0;
    label(
        draw,
        origin,
        &name,
        [title.1.unwrap_or(middle).floor(), 6.0],
    );
    let name = tr(host, "container.inventory");
    label(draw, origin, &name, [inventory, size[1] - 94.0]);
}

pub fn energy(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], now: i32, full: i32) {
    let [width, height] = ENERGY;
    blit(draw, origin, "energy", [0.0, 0.0, width, height], at);
    let filled = bar(now, full, height as i32);
    let top = height - filled;
    let from = [width, top, width, filled];
    blit(draw, origin, "energy", from, [at[0], at[1] + top]);
}

pub fn energy_line(at: [f32; 2], place: [f32; 2], now: i32, full: i32) -> Option<String> {
    over(at, place, ENERGY).then(|| format!("{} / {} FE", grouped(now), grouped(full)))
}

/// A stack with its count.
pub fn item(draw: &mut dyn DrawContext, origin: [f32; 2], stack: &ItemStack, at: [f32; 2]) {
    let count = (stack.count() > 1).then(|| stack.count().to_string());
    let at = [origin[0] + at[0], origin[1] + at[1]];
    draw.gui_draw_item_tinted(stack, at, Some(count.as_deref().unwrap_or("")), WHITE);
}

pub fn ghost(draw: &mut dyn DrawContext, origin: [f32; 2], stack: &ItemStack, at: [f32; 2]) {
    let at = [origin[0] + at[0], origin[1] + at[1]];
    draw.gui_draw_item_tinted(stack, at, Some(""), GHOST);
}

pub fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.into())
}

/// A translation with its `%s` filled in.
pub fn tr_with(host: &dyn ClientHost, key: &str, words: &[&str]) -> String {
    words
        .iter()
        .fold(tr(host, key), |text, word| text.replacen("%s", word, 1))
}

pub fn tip(host: &dyn ClientHost, key: &str) -> String {
    tr(host, &format!("tooltip.extendedcrafting.{key}"))
}

/// What the player's game knows about the block whose screen is open.
pub fn open_block(host: &dyn ClientHost) -> Option<Compound> {
    let level = host.level(host.dimension())?;
    host.block_entity(level, host.screen_pos()?)?.data(host)
}

/// `n` by `n` slots from `at`.
pub fn grid(n: usize, at: [f32; 2]) -> impl Iterator<Item = [f32; 2]> {
    (0..n * n).map(move |cell| cell_at(n, at, cell))
}

pub fn cell_at(n: usize, at: [f32; 2], cell: usize) -> [f32; 2] {
    let step = |cells: usize| cells as f32 * 18.0;
    [at[0] + step(cell % n), at[1] + step(cell / n)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_has_edges() {
        assert!(over([5.0, 5.0], [5.0, 5.0], [16.0, 16.0]));
        assert!(!over([21.0, 5.0], [5.0, 5.0], [16.0, 16.0]));
        assert!(!over([4.9, 5.0], [5.0, 5.0], [16.0, 16.0]));
    }

    #[test]
    fn slots_go_row_by_row() {
        let slots: Vec<_> = grid(9, [8.0, 18.0]).collect();
        assert_eq!(slots.len(), 81);
        assert_eq!((slots[8], slots[9]), ([152.0, 18.0], [8.0, 36.0]));
        assert_eq!(slots[80], [152.0, 162.0]);
    }
}
