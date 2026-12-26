//! The list of recipes beside a screen. JEI for Horizon can't show other mods' kinds of recipes, so
//! the mod shows its own: a click lays the ingredients out, or shows where they go.
use std::sync::{Mutex, PoisonError};

use mod_api::{ClientHost, DrawContext, ItemStack};

use crate::gui::{self, button, over};
use crate::recipes::{Craft, Need};
use crate::rules::grouped;

const COLUMNS: usize = 4;
const CELL: f32 = 18.0;
const EDGE: f32 = 5.0;
/// Between the screen and the list.
const GAP: f32 = 3.0;
const HEAD: f32 = 12.0;
pub const WIDTH: f32 = COLUMNS as f32 * CELL + 2.0 * EDGE;

struct View {
    /// The screen it is about: another one starts from the first page.
    screen: String,
    page: usize,
    /// The recipe last clicked, shown in the grid.
    chosen: Option<String>,
}

static VIEW: Mutex<View> = Mutex::new(View {
    screen: String::new(),
    page: 0,
    chosen: None,
});

fn view<T>(screen: &str, change: impl FnOnce(&mut View) -> T) -> T {
    let mut view = VIEW.lock().unwrap_or_else(PoisonError::into_inner);
    if view.screen != screen {
        *view = View {
            screen: screen.into(),
            page: 0,
            chosen: None,
        };
    }
    change(&mut view)
}

/// The list beside a screen of `size`, with `count` recipes.
pub struct Panel<'a> {
    pub screen: &'a str,
    pub size: [f32; 2],
    pub count: usize,
}

impl Panel<'_> {
    fn left(&self) -> f32 {
        self.size[0] + GAP
    }

    fn rows(&self) -> usize {
        (((self.size[1] - HEAD - 2.0 * EDGE) / CELL) as usize).max(1)
    }

    fn pages(&self) -> usize {
        self.count.div_ceil(self.rows() * COLUMNS).max(1)
    }

    fn page(&self) -> usize {
        view(self.screen, |view| view.page).min(self.pages() - 1)
    }

    /// The recipe at a place on the screen.
    fn recipe_at(&self, at: [f32; 2]) -> Option<usize> {
        let x = (at[0] - self.left() - EDGE) / CELL;
        let y = (at[1] - EDGE - HEAD) / CELL;
        if x < 0.0 || y < 0.0 || x >= COLUMNS as f32 || y >= self.rows() as f32 {
            return None;
        }
        let cell = x as usize + y as usize * COLUMNS;
        let nth = self.page() * self.rows() * COLUMNS + cell;
        (nth < self.count).then_some(nth)
    }

    pub fn draw<'a>(
        &self,
        draw: &mut dyn DrawContext,
        origin: [f32; 2],
        result: impl Fn(usize) -> &'a ItemStack,
    ) {
        if self.count == 0 {
            return;
        }
        let [left, top] = [origin[0] + self.left(), origin[1]];
        let height = self.rows() as f32 * CELL + HEAD + 2.0 * EDGE;
        draw.fill([left, top, WIDTH, height], 0xFF00_0000);
        draw.fill(
            [left + 1.0, top + 1.0, WIDTH - 2.0, height - 2.0],
            0xFFFF_FFFF,
        );
        draw.fill(
            [left + 2.0, top + 2.0, WIDTH - 3.0, height - 3.0],
            0xFF55_5555,
        );
        draw.fill(
            [left + 2.0, top + 2.0, WIDTH - 4.0, height - 4.0],
            0xFFC6_C6C6,
        );
        let page = self.page();
        let number = format!("{}/{}", page + 1, self.pages());
        let middle = left + (WIDTH - draw.text_width(&number)) / 2.0;
        draw.text(&number, [middle, top + EDGE], gui::LABEL, false);
        if self.pages() > 1 {
            draw.text("<", [left + EDGE + 2.0, top + EDGE], gui::LABEL, false);
            draw.text(
                ">",
                [left + WIDTH - EDGE - 7.0, top + EDGE],
                gui::LABEL,
                false,
            );
        }
        let first = page * self.rows() * COLUMNS;
        for nth in first..self.count.min(first + self.rows() * COLUMNS) {
            let cell = nth - first;
            let x = self.left() + EDGE + (cell % COLUMNS) as f32 * CELL + 1.0;
            let y = EDGE + HEAD + (cell / COLUMNS) as f32 * CELL + 1.0;
            gui::item(draw, origin, result(nth), [x, y]);
        }
    }

    /// Whether the press was on the list, and on which recipe.
    pub fn pressed(&self, at: [f32; 2], right: bool) -> Option<Option<usize>> {
        let height = self.rows() as f32 * CELL + HEAD + 2.0 * EDGE;
        if self.count == 0 || !over(at, [self.left(), 0.0], [WIDTH, height]) {
            return None;
        }
        if at[1] < EDGE + HEAD {
            let pages = self.pages();
            let back = right || at[0] < self.left() + WIDTH / 2.0;
            let step = if back { pages - 1 } else { 1 };
            let page = (self.page() + step) % pages;
            view(self.screen, |view| view.page = page);
            return Some(None);
        }
        Some(self.recipe_at(at))
    }

    pub fn hovered(&self, at: [f32; 2]) -> Option<usize> {
        self.recipe_at(at)
    }
}

/// A press on a list of grid recipes: the button for the server to lay the recipe out.
pub fn choose(
    host: &dyn ClientHost,
    panel: &Panel<'_>,
    crafts: &[(usize, &Craft)],
    at: [f32; 2],
    right: bool,
) -> Option<i32> {
    let Some(nth) = panel.pressed(at, right)? else {
        return Some(button::NOTHING);
    };
    let (number, craft) = crafts.get(nth)?;
    let again = view(panel.screen, |view| {
        let again = view.chosen.as_ref() == Some(&craft.id);
        view.chosen = (!(right && again)).then(|| craft.id.clone());
        again
    });
    if right && again {
        return Some(button::NOTHING);
    }
    let first = if host.modifiers().shift() {
        button::FILL_ALL
    } else {
        button::FILL
    };
    Some(first + i32::try_from(*number).ok()?)
}

/// The recipe last clicked for this screen.
pub fn chosen<'a>(screen: &str, crafts: &[(usize, &'a Craft)]) -> Option<&'a Craft> {
    let id = view(screen, |view| view.chosen.clone())?;
    let craft = crafts.iter().find(|(_, craft)| craft.id == id);
    craft.map(|&(_, craft)| craft)
}

/// Shows, faintly, what the chosen recipe asks for in the empty cells.
pub fn ghosts(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    craft: &Craft,
    n: usize,
    grid: [f32; 2],
) {
    let menu = host.screen_menu();
    for (at, need) in craft.layout(n) {
        let empty = menu.and_then(|menu| menu.slot(host, at)) == Some(None);
        if let Some(stack) = turn(host, need).filter(|_| empty) {
            gui::ghost(draw, origin, stack, gui::cell_at(n, grid, at));
        }
    }
}

/// The items that fit, one a second.
fn turn<'a>(host: &dyn ClientHost, need: &'a Need) -> Option<&'a ItemStack> {
    let level = host.level(host.dimension())?;
    let second = usize::try_from(level.game_time(host)? / 20).ok()?;
    need.shown.get(second % need.shown.len().max(1))
}

/// A recipe's name and what it takes, for a tooltip.
pub fn describe<'a>(
    host: &dyn ClientHost,
    result: &ItemStack,
    needs: impl Iterator<Item = (&'a Need, i32)>,
    more: Vec<String>,
) -> Vec<String> {
    let mut takes: Vec<(String, i32)> = Vec::new();
    for (need, count) in needs {
        let name = turn(host, need).map_or("?".into(), |stack| host.hover_name(stack));
        match takes.iter_mut().find(|(other, _)| *other == name) {
            Some((_, sum)) => *sum += count,
            None => takes.push((name, count)),
        }
    }
    let mut lines = vec![host.hover_name(result)];
    const MOST: usize = 12;
    let rest = takes.len().saturating_sub(MOST);
    let takes = takes.into_iter().take(MOST);
    lines.extend(takes.map(|(name, count)| format!("§7{}x {name}", grouped(count))));
    if rest > 0 {
        let key = "tooltip.extendedcrafting.and_x_more";
        lines.push(format!(
            "§7{}",
            gui::tr_with(host, key, &[&rest.to_string()])
        ));
    }
    lines.extend(more.into_iter().map(|line| format!("§8{line}")));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_finds_its_recipe() {
        let panel = Panel {
            screen: "test:recipes",
            size: [176.0, 170.0],
            count: 40,
        };
        assert_eq!((panel.rows(), panel.pages()), (8, 2));
        let cell = |x: f32, y: f32| [179.0 + 5.0 + x * 18.0 + 9.0, 17.0 + y * 18.0 + 9.0];
        assert_eq!(panel.pressed(cell(0.0, 0.0), false), Some(Some(0)));
        assert_eq!(panel.pressed(cell(3.0, 1.0), false), Some(Some(7)));
        assert_eq!(panel.pressed([10.0, 10.0], false), None);
        // The header turns the page, and goes around.
        assert_eq!(panel.pressed([250.0, 6.0], false), Some(None));
        assert_eq!(panel.pressed(cell(0.0, 0.0), false), Some(Some(32)));
        assert_eq!(panel.pressed(cell(0.0, 4.0), false), Some(None));
        assert_eq!(panel.pressed([250.0, 6.0], false), Some(None));
        assert_eq!(panel.page(), 0);
    }

    #[test]
    fn no_recipes_no_list() {
        let panel = Panel {
            screen: "test:empty",
            size: [176.0, 170.0],
            count: 0,
        };
        assert_eq!(panel.pressed([200.0, 40.0], false), None);
    }
}
