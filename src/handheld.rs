//! What works in the hand: the Handheld Crafting Table and the Recipe Maker.
use mod_api::serde_json::{Map, Value, json};
use mod_api::text::{TextClick, TextStyle};
use mod_api::{
    BlockEntityRef, ClientHost, Component, Hand, HostSide, InteractionResult, ItemKey, ItemPart,
    ItemStack, OnItemUseFirstEvent, PlayerRef, Registrar, ServerHost, Text, TooltipEvent,
    UseItemEvent,
};

use crate::nbt::Tag;
use crate::{MOD, config, rules};

pub const MODE: &str = "extendedcrafting:recipe_maker_mode";
const GRAY: u32 = 0xAAAA_AAFF;
/// The letters a pattern uses, and so the most different items it has.
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

pub fn register(r: &mut dyn Registrar) {
    let table = r.item_key("extendedcrafting:handheld_table");
    r.item_part(table, HandheldTable { item: table });
    let maker = r.item_key("extendedcrafting:recipe_maker");
    r.item_part(maker, RecipeMaker);
}

struct HandheldTable {
    item: ItemKey,
}

#[mod_api::horizon_part]
impl ItemPart for HandheldTable {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        let mut menus = host.menu_keys().into_iter();
        let menu = menus.find(|menu| menu.id(host) == "minecraft:crafting")?;
        let open = player.open_station(host, menu, vec![], vec![self.item]);
        open.ok()??;
        Some(InteractionResult::SuccessServer)
    }
}

/// Whether the Recipe Maker writes shapeless recipes.
struct Mode;

impl Component for Mode {
    type Value = bool;
    fn id(&self) -> &str {
        MODE
    }
    fn decode(&self, value: &Tag) -> Option<bool> {
        match value {
            Tag::Byte(shapeless) => Some(*shapeless != 0),
            _ => None,
        }
    }
    fn encode(&self, shapeless: bool) -> Tag {
        Tag::Byte(shapeless.into())
    }
}

fn mode_name(shapeless: bool) -> &'static str {
    if shapeless { "Shapeless" } else { "Shaped" }
}

struct RecipeMaker;

#[mod_api::horizon_part]
impl ItemPart for RecipeMaker {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.entity().level(host)?;
        let name = level.block(host, click.pos)?.id(host);
        let name = name.strip_prefix(MOD)?.strip_prefix(':')?;
        let block = host.block_entity(level, click.pos)?;
        let shapeless = event.stack.get(&Mode).unwrap_or(false);
        let made = if name == "crafting_core" {
            combination(host, level, click.pos, block)
        } else {
            let (kind, tier) = machine(name)?;
            grid(host, block, kind, tier, shapeless)
        };
        let line = match made? {
            Ok(json) => {
                let text = format!("{json:#}");
                let mut style = TextStyle::default();
                style.color = Some("green".into());
                style.underlined = Some(true);
                style.click = Some(TextClick::CopyToClipboard(text));
                Text::literal("[Extended Crafting] Click here to copy the recipe.")
                    .with_style(style)
            }
            Err(line) => line,
        };
        let _ = player.tell(host, line);
        Some(InteractionResult::SuccessServer)
    }

    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        if event.hand != Hand::Main || player.is_secondary_use_active(host) != Some(true) {
            return None;
        }
        change_mode(host, player, event.stack)?;
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let _ = host;
        let shapeless = event.stack.get(&Mode).unwrap_or(false);
        for (key, value) in [("type", "Datapack"), ("mode", mode_name(shapeless))] {
            let value = vec![Text::literal(value)];
            let line = Text::translate(format!("tooltip.{MOD}.{key}"), value);
            event.lines.push((line, GRAY));
        }
    }
}

fn change_mode(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) -> Option<()> {
    let shapeless = !stack.get(&Mode).unwrap_or(false);
    let mut stack = stack.clone();
    stack.set(&Mode, shapeless).ok()?;
    let slot = player.selected_slot(host)?;
    player
        .set_inventory_slot(host, slot as u32, Some(stack))
        .ok()?;
    let name = vec![Text::literal(mode_name(shapeless))];
    let line = Text::translate(format!("message.{MOD}.changed_mode"), name);
    let _ = player.tell(host, line);
    Some(())
}

/// The kind of recipe a block makes, and the side of its grid.
fn machine(name: &str) -> Option<(&'static str, usize)> {
    Some(match name.strip_prefix("auto_").unwrap_or(name) {
        "basic_table" | "basic_auto_table" => ("table", 1),
        "advanced_table" | "advanced_auto_table" => ("table", 2),
        "elite_table" | "elite_auto_table" => ("table", 3),
        "ultimate_table" | "ultimate_auto_table" => ("table", 4),
        "ender_crafter" => ("ender_crafter", 1),
        "flux_crafter" => ("flux_crafter", 1),
        _ => return None,
    })
}

type Made = Option<Result<Value, Text>>;

fn grid(
    host: &mut dyn ServerHost,
    block: BlockEntityRef,
    kind: &str,
    tier: usize,
    shapeless: bool,
) -> Made {
    let n = rules::side(tier);
    let cells: Vec<Option<Value>> = (0..(n * n) as u32)
        .map(|slot| {
            let stack = block.item_slot(host, slot).ok().flatten();
            stack.map(|stack| ingredient(host, &stack))
        })
        .collect();
    let shape = if shapeless { "shapeless" } else { "shaped" };
    let mut json = Map::new();
    json.insert("type".into(), format!("{MOD}:{shape}_{kind}").into());
    if kind == "flux_crafter" {
        json.insert("power_required".into(), 100_000.into());
        json.insert("power_rate".into(), config::get().flux_rate.into());
    }
    if shapeless {
        let there: Vec<Value> = cells.into_iter().flatten().collect();
        if there.is_empty() {
            return None;
        }
        json.insert("ingredients".into(), there.into());
    } else {
        let Some((rows, key)) = pattern(n, &cells)? else {
            let most = vec![Text::literal(LETTERS.len().to_string())];
            let key = format!("message.{MOD}.max_unique_items_exceeded");
            return Some(Err(Text::translate(key, most)));
        };
        json.insert("pattern".into(), rows.into());
        json.insert("key".into(), key.into());
    }
    json.insert("result".into(), json!({"id": ""}));
    Some(Ok(json.into()))
}

/// The rows and their key. None for an empty grid, `Some(None)` for too many different items.
#[allow(clippy::type_complexity)]
fn pattern(n: usize, cells: &[Option<Value>]) -> Option<Option<(Vec<String>, Map<String, Value>)>> {
    let filled: Vec<bool> = cells.iter().map(Option::is_some).collect();
    let [left, top, width, height] = rules::bounds(n, &filled)?;
    let mut kinds: Vec<&Value> = Vec::new();
    let mut rows = Vec::new();
    for y in top..top + height {
        let mut row = String::new();
        for cell in &cells[y * n + left..y * n + left + width] {
            let Some(cell) = cell else {
                row.push(' ');
                continue;
            };
            let known = kinds.iter().position(|kind| *kind == cell);
            let nth = known.unwrap_or(kinds.len());
            if known.is_none() {
                kinds.push(cell);
            }
            let Some(letter) = LETTERS.chars().nth(nth) else {
                return Some(None);
            };
            row.push(letter);
        }
        rows.push(row);
    }
    let key = LETTERS.chars().zip(kinds);
    let key = key.map(|(letter, kind)| (letter.to_string(), kind.clone()));
    Some(Some((rows, key.collect())))
}

/// A stack as recipe JSON, with its components when it has any of its own.
fn ingredient(host: &dyn ServerHost, stack: &ItemStack) -> Value {
    let id = stack.item().id(host);
    let components = host
        .item_to_json(Some(stack))
        .ok()
        .and_then(|json| json.parse::<Value>().ok())
        .and_then(|json| json.get("components").cloned())
        .filter(|components| components.as_object().is_some_and(|all| !all.is_empty()));
    match components {
        Some(components) if config::get().recipe_maker_components => json!({
            "type": "neoforge:components",
            "items": id,
            "components": components,
        }),
        _ => id.into(),
    }
}

fn combination(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    core: BlockEntityRef,
) -> Made {
    let input = core.item_slot(host, 0).ok()??;
    let mut around: Vec<Value> = Vec::new();
    for z in -3..=3 {
        for x in -3..=3 {
            let at = [pos[0] + x, pos[1], pos[2] + z];
            let block = level.block(host, at).map(|block| block.id(host));
            if block.as_deref() != Some("extendedcrafting:pedestal") {
                continue;
            }
            let block = host.block_entity(level, at)?;
            if let Some(stack) = block.item_slot(host, 0).ok()? {
                around.push(ingredient(host, &stack));
            }
        }
    }
    Some(Ok(json!({
        "type": "extendedcrafting:combination",
        "power_cost": 100_000,
        "input": ingredient(host, &input),
        "ingredients": around,
        "result": {"id": ""},
    })))
}

/// Adds the line to a table's tooltip that says which tier it is.
pub struct Tier(pub usize);

#[mod_api::horizon_part]
impl ItemPart for Tier {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let tier = vec![Text::literal(self.0.to_string())];
        let line = Text::translate(format!("tooltip.{MOD}.tier"), tier);
        event.lines.push((line, GRAY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_becomes_a_pattern() {
        let cell = |id: &str| Some(Value::from(id));
        let cells = [
            None,
            None,
            None,
            None,
            cell("a"),
            cell("b"),
            None,
            None,
            cell("a"),
        ];
        let (rows, key) = pattern(3, &cells).unwrap().unwrap();
        assert_eq!(rows, ["AB", " A"]);
        assert_eq!(key["B"], "b");
        assert!(pattern(3, &vec![None; 9]).is_none());
        let many: Vec<_> = (0..81).map(|nth| cell(&nth.to_string())).collect();
        assert_eq!(pattern(9, &many), Some(None));
    }

    #[test]
    fn every_grid_has_a_kind() {
        assert_eq!(machine("elite_auto_table"), Some(("table", 3)));
        assert_eq!(machine("auto_flux_crafter"), Some(("flux_crafter", 1)));
        assert_eq!(machine("compressor"), None);
    }
}
