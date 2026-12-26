//! The mod's rules without any game types, so tests run without the game.

/// Where the filled cells of an `n` by `n` grid are: left, top, width and height.
pub fn bounds(n: usize, filled: &[bool]) -> Option<[usize; 4]> {
    let cells = || (0..n * n).filter(|&at| filled.get(at) == Some(&true));
    let left = cells().map(|at| at % n).min()?;
    let right = cells().map(|at| at % n).max()?;
    let top = cells().next()? / n;
    let bottom = cells().next_back()? / n;
    Some([left, top, right - left + 1, bottom - top + 1])
}

/// Whether a pattern of `size` lies in the grid, as drawn or mirrored. `wanted` says which cells of
/// the pattern ask for something, and `fits` whether a grid cell holds what a pattern cell asks for.
pub fn shaped(
    n: usize,
    filled: &[bool],
    size: [usize; 2],
    wanted: &[bool],
    mut fits: impl FnMut(usize, usize) -> bool,
) -> bool {
    let Some([left, top, width, height]) = bounds(n, filled) else {
        return false;
    };
    if [width, height] != size {
        return false;
    }
    [false, true].into_iter().any(|mirrored| {
        (0..width * height).all(|cell| {
            let (x, y) = (cell % width, cell / width);
            let x = if mirrored { width - 1 - x } else { x };
            let at = left + x + (top + y) * n;
            filled[at] == wanted[cell] && (!filled[at] || fits(cell, at))
        })
    })
}

/// Whether each of `count` things can go with a need of its own, using up every need.
pub fn pairs(count: usize, fits: impl Fn(usize, usize) -> bool) -> bool {
    /// Finds a need for `thing`, moving earlier things to other needs when that helps.
    fn seat(
        thing: usize,
        fits: &[Vec<bool>],
        seen: &mut [bool],
        taken: &mut [Option<usize>],
    ) -> bool {
        for need in 0..taken.len() {
            if seen[need] || !fits[thing][need] {
                continue;
            }
            seen[need] = true;
            if taken[need].is_none_or(|other| seat(other, fits, seen, taken)) {
                taken[need] = Some(thing);
                return true;
            }
        }
        false
    }
    let table: Vec<Vec<bool>> = (0..count)
        .map(|thing| (0..count).map(|need| fits(thing, need)).collect())
        .collect();
    let mut taken = vec![None; count];
    (0..count).all(|thing| seat(thing, &table, &mut vec![false; count], &mut taken))
}

/// The smallest table (1 to 4) with room for a side of `side` cells.
pub fn tier(side: usize) -> usize {
    (side.max(3) - 1).div_ceil(2).min(4)
}

/// The side of a table's grid.
pub fn side(tier: usize) -> usize {
    tier * 2 + 1
}

/// Whether a recipe that asks for table `wanted` (0 for any) can be made at table `tier`.
pub fn tier_allows(wanted: usize, tier: usize) -> bool {
    wanted == 0 || wanted == tier
}

/// How long an Ender Crafter takes, in ticks.
pub fn ender_ticks(seconds: i32, effectiveness: f64, alternators: usize) -> i32 {
    let ticks = 20.0 * f64::from(seconds);
    (ticks - ticks * effectiveness * alternators as f64).max(20.0) as i32
}

/// One grid slot as the feeder sees it: whether the item belongs there, how many are there, and
/// how many fit.
#[derive(Clone, Copy)]
pub struct Feed {
    pub belongs: bool,
    pub count: u32,
    pub most: u32,
}

/// The slot the next item goes to: the first empty one, else the one with the fewest.
pub fn feed(slots: &[Feed]) -> Option<usize> {
    let open = || slots.iter().enumerate().filter(|(_, slot)| slot.belongs);
    open()
        .find(|(_, slot)| slot.count == 0)
        .or_else(|| {
            open()
                .filter(|(_, slot)| slot.count < slot.most)
                .min_by_key(|(_, slot)| slot.count)
        })
        .map(|(at, _)| at)
}

/// A number in two menu data slots, which carry 16 bits each.
pub fn split(number: i32) -> [i32; 2] {
    [number & 0xFFFF, (number >> 16) & 0xFFFF]
}

/// The number that starts at data slot `at`.
pub fn join(data: &[i32], at: usize) -> i32 {
    let half = |at| data.get(at).copied().unwrap_or(0) & 0xFFFF;
    half(at) | half(at + 1) << 16
}

/// How far a floating item has turned, in degrees, and how high it bobs, in blocks, after `ticks`.
pub fn hover(ticks: f64) -> (f32, f32) {
    // The original counts time in steps of 800 ms, 16 ticks, and turns 40 degrees in each.
    let steps = ticks / 16.0;
    ((steps * 40.0 % 360.0) as f32, (steps.sin() * 0.065) as f32)
}

/// `size` pixels of a bar that is `now` of `full`.
pub fn bar(now: i32, full: i32, size: i32) -> f32 {
    if now <= 0 || full <= 0 {
        return 0.0;
    }
    (i64::from(now.min(full)) * i64::from(size) / i64::from(full)) as f32
}

/// `1234567` as `1,234,567`.
pub fn grouped(number: i32) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = String::from(if number < 0 { "-" } else { "" });
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The colour at `turn` (0 to 1) around the colour wheel, ARGB.
pub fn rainbow(turn: f32) -> u32 {
    let hue = turn.rem_euclid(1.0) * 6.0;
    let rise = ((hue % 1.0) * 255.0) as u32;
    let fall = 255 - rise;
    let [r, g, b] = match hue as u32 {
        0 => [255, rise, 0],
        1 => [fall, 255, 0],
        2 => [0, 255, rise],
        3 => [0, fall, 255],
        4 => [rise, 0, 255],
        _ => [255, 0, fall],
    };
    0xFF00_0000 | r << 16 | g << 8 | b
}

/// Takes `amount` off the newest entries first; entries left empty go.
pub fn consume<T>(entries: &mut Vec<(T, i32)>, mut amount: i32) {
    while amount > 0 {
        let Some((_, count)) = entries.last_mut() else {
            return;
        };
        if *count > amount {
            *count -= amount;
            return;
        }
        amount -= *count;
        entries.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&str]) -> (usize, Vec<bool>, Vec<char>) {
        let cells: Vec<char> = rows.iter().flat_map(|row| row.chars()).collect();
        let filled = cells.iter().map(|&cell| cell != ' ').collect();
        (rows.len(), filled, cells)
    }

    fn makes(rows: &[&str], pattern: &[&str]) -> bool {
        let (n, filled, cells) = grid(rows);
        let wants: Vec<char> = pattern.iter().flat_map(|row| row.chars()).collect();
        let wanted: Vec<bool> = wants.iter().map(|&want| want != ' ').collect();
        let size = [pattern[0].len(), pattern.len()];
        shaped(n, &filled, size, &wanted, |cell, at| {
            wants[cell] == cells[at]
        })
    }

    #[test]
    fn floating_items_turn_once_in_seven_seconds() {
        assert_eq!(hover(0.0), (0.0, 0.0));
        assert!((hover(20.0).0 - 50.0).abs() < 0.01);
        assert!(hover(144.0).0.abs() < 0.01);
        assert!((0..2_000).all(|tick| hover(f64::from(tick)).1.abs() <= 0.065));
    }

    #[test]
    fn a_pattern_works_anywhere_and_mirrored() {
        let stairs = ["a ", "ab"];
        assert!(makes(&["   ", " a ", " ab"], &stairs));
        assert!(makes(&[" a ", "ba ", "   "], &stairs));
        assert!(!makes(&["ab ", "a  ", "   "], &stairs), "upside down");
        assert!(!makes(&["a b", "ab ", "   "], &stairs), "something extra");
        assert!(!makes(&["a  ", "bb ", "   "], &stairs), "wrong item");
        assert!(!makes(&["   ", "   ", "   "], &stairs));
    }

    #[test]
    fn a_hole_in_the_pattern_must_be_empty() {
        let ring = ["aaa", "a a", "aaa"];
        assert!(makes(&ring, &ring));
        assert!(!makes(&["aaa", "aaa", "aaa"], &ring));
    }

    #[test]
    fn a_full_9x9_works() {
        let rows = ["abcdefghi"; 9];
        assert!(makes(&rows, &rows));
        let mirrored = ["ihgfedcba"; 9];
        assert!(makes(&mirrored, &rows));
    }

    #[test]
    fn loose_ingredients_find_their_places() {
        // The first thing fits both needs and must leave the first one to the second thing.
        let fits = [[true, true], [true, false]];
        assert!(pairs(2, |thing, need| fits[thing][need]));
        let fits = [[true, false], [true, false]];
        assert!(!pairs(2, |thing, need| fits[thing][need]));
        assert!(pairs(81, |thing, need| thing + need == 80));
        assert!(pairs(0, |_, _| false));
    }

    #[test]
    fn tables_by_size() {
        let tiers: Vec<usize> = (1..=9).map(tier).collect();
        assert_eq!(tiers, [1, 1, 1, 2, 2, 3, 3, 4, 4]);
        assert_eq!([1, 2, 3, 4].map(side), [3, 5, 7, 9]);
        assert!(tier_allows(0, 3) && tier_allows(3, 3) && !tier_allows(4, 3));
    }

    #[test]
    fn alternators_save_a_percent_each() {
        assert_eq!(ender_ticks(60, 0.01, 1), 1188);
        assert_eq!(ender_ticks(60, 0.01, 50), 600);
        assert_eq!(ender_ticks(60, 0.01, 342), 20);
        assert_eq!(ender_ticks(0, 0.01, 1), 20);
    }

    #[test]
    fn the_feeder_fills_empty_slots_first() {
        let slot = |belongs, count| Feed {
            belongs,
            count,
            most: 64,
        };
        assert_eq!(
            feed(&[slot(false, 0), slot(true, 3), slot(true, 0)]),
            Some(2)
        );
        assert_eq!(
            feed(&[slot(true, 3), slot(true, 2), slot(true, 2)]),
            Some(1)
        );
        assert_eq!(feed(&[slot(true, 64), slot(false, 0)]), None);
        assert_eq!(feed(&[]), None);
    }

    #[test]
    fn big_numbers_survive_the_menu() {
        for number in [0, 1, 65_535, 65_536, 5_000_000, i32::MAX] {
            // A data slot is a signed 16-bit number when it arrives.
            let sent = split(number).map(|half| i32::from(half as i16));
            assert_eq!(join(&sent, 0), number);
        }
        assert_eq!(join(&[], 0), 0);
    }

    #[test]
    fn bars_and_numbers() {
        assert_eq!(bar(5_000_000, 10_000_000, 78), 39.0);
        assert_eq!(bar(i32::MAX, i32::MAX, 78), 78.0);
        assert_eq!(bar(20, 10, 24), 24.0);
        assert_eq!(bar(5, 0, 24), 0.0);
        assert_eq!(grouped(5_000_000), "5,000,000");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(-1_000), "-1,000");
    }

    #[test]
    fn the_rainbow_goes_around() {
        assert_eq!(rainbow(0.0), 0xFFFF_0000);
        assert_eq!(rainbow(1.0), rainbow(0.0));
        assert_eq!(rainbow(1.0 / 3.0) & 0xFF00, 0xFF00);
    }

    #[test]
    fn the_newest_materials_go_first() {
        let mut inputs = vec![("a", 10), ("b", 5)];
        consume(&mut inputs, 7);
        assert_eq!(inputs, [("a", 8)]);
        consume(&mut inputs, 8);
        assert!(inputs.is_empty());
        consume(&mut inputs, 1);
    }
}
