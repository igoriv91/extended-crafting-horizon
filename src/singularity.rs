//! Singularities: one item whose component says which kind it is. The kinds are the files in
//! `config/extendedcrafting/singularities/`, in the original's format.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use mod_api::serde_json::{Value, json};
use mod_api::{
    BlockAndTintGetter, BlockMetadata, BlockState, BlockTintSource, ClientHost, Component,
    ConfigPath, Host, ItemNameEvent, ItemPart, ItemStack, ItemTintSourceEvent, Registrar, Text,
    TooltipEvent,
};

use crate::nbt::{self, Tag};
use crate::{MOD, config, recipes, rules};

pub const ITEM: &str = "extendedcrafting:singularity";
pub const COMPONENT: &str = "extendedcrafting:singularity_id";
pub const TINT: &str = "extendedcrafting:singularity";
pub const RAINBOW: &str = "extendedcrafting:rainbow";
const FOLDER: &str = "extendedcrafting/singularities";
/// Ticks the rainbow takes to go around.
const TURN: u32 = 360;
/// Counted here: items are also drawn where there is no world to ask for the time.
static TICKS: AtomicU32 = AtomicU32::new(0);

pub fn tick() {
    TICKS.fetch_add(1, Ordering::Relaxed);
}

const OPAQUE: u32 = 0xFF00_0000;

/// The kinds written when the folder is missing: name, overlay, underlay, material.
const DEFAULTS: [(&str, u32, u32, &str); 19] = [
    ("coal", 0x363739, 0x261E24, "minecraft:coal"),
    ("copper", 0xFA977C, 0xBC5430, "minecraft:copper_ingot"),
    ("iron", 0xE1E1E1, 0x6C6C6C, "minecraft:iron_ingot"),
    ("lapis_lazuli", 0x678DEA, 0x1B53A7, "minecraft:lapis_lazuli"),
    ("redstone", 0xFF0000, 0x8A0901, "minecraft:redstone"),
    ("glowstone", 0xFFD38F, 0xA06135, "minecraft:glowstone_dust"),
    ("gold", 0xFDF55F, 0xD98E04, "minecraft:gold_ingot"),
    ("diamond", 0xA6FCE9, 0x1AACA8, "minecraft:diamond"),
    ("emerald", 0x7DF8AC, 0x008E1A, "minecraft:emerald"),
    ("aluminum", 0xCACCDA, 0x9A9CA6, "#c:ingots/aluminum"),
    ("tin", 0xA0BEBD, 0x527889, "#c:ingots/tin"),
    ("bronze", 0xD99F43, 0xBB6B3B, "#c:ingots/bronze"),
    ("silver", 0xC0CDD2, 0x5F6E7C, "#c:ingots/silver"),
    ("lead", 0x6C7D92, 0x323562, "#c:ingots/lead"),
    ("steel", 0x565656, 0x232323, "#c:ingots/steel"),
    ("nickel", 0xE1D798, 0xB1976C, "#c:ingots/nickel"),
    ("electrum", 0xF5F18E, 0x9E8D3E, "#c:ingots/electrum"),
    ("invar", 0xBCC5BB, 0x5D7877, "#c:ingots/invar"),
    ("platinum", 0x6FEAEF, 0x57B8BC, "#c:ingots/platinum"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Singularity {
    pub id: String,
    pub name: String,
    pub overlay: u32,
    pub underlay: u32,
    /// The material, as recipe JSON.
    pub ingredient: String,
    pub count: Option<i32>,
    pub in_ultimate: bool,
}

/// The kinds this game knows: the server's, also in the games of its players.
static KINDS: Mutex<Vec<Singularity>> = Mutex::new(Vec::new());

fn kinds() -> std::sync::MutexGuard<'static, Vec<Singularity>> {
    KINDS.lock().unwrap_or_else(PoisonError::into_inner)
}

struct IdComponent;

impl Component for IdComponent {
    type Value = String;
    fn id(&self) -> &str {
        COMPONENT
    }
    fn decode(&self, value: &Tag) -> Option<String> {
        match value {
            Tag::String(id) => Some(id.to_string_lossy()),
            _ => None,
        }
    }
    fn encode(&self, value: String) -> Tag {
        nbt::text(&value)
    }
}

impl Singularity {
    pub fn stack(&self, host: &dyn Host) -> Option<ItemStack> {
        let mut stack = recipes::item(host, ITEM)?;
        stack.set(&IdComponent, self.id.clone()).ok()?;
        Some(stack)
    }

    fn of(stack: &ItemStack) -> Option<Self> {
        let id = stack.get(&IdComponent)?;
        kinds().iter().find(|kind| kind.id == id).cloned()
    }

    /// Reads one of the files. None for one that is off or broken.
    pub fn read(id: &str, text: &str) -> Option<Self> {
        let json: Value = text.parse().ok()?;
        let flag = |key: &str| json.get(key).and_then(Value::as_bool).unwrap_or(true);
        if !flag("enabled") {
            return None;
        }
        let count = json.get("ingredient_count").and_then(Value::as_i64);
        Some(Self {
            id: id.into(),
            name: json.get("name")?.as_str()?.into(),
            overlay: color(json.get("overlay_color")?)?,
            underlay: color(json.get("underlay_color")?)?,
            ingredient: json.get("ingredient")?.to_string(),
            count: count.and_then(|count| i32::try_from(count).ok()),
            in_ultimate: flag("in_ultimate_singularity"),
        })
    }

    fn write(&self) -> String {
        let hex = |color: u32| format!("{:06x}", color & !OPAQUE);
        let ingredient: Value = self.ingredient.parse().unwrap_or_default();
        let mut json = json!({
            "name": self.name,
            "overlay_color": hex(self.overlay),
            "underlay_color": hex(self.underlay),
            "ingredient": ingredient,
            "in_ultimate_singularity": self.in_ultimate,
        });
        if let Some(count) = self.count {
            json["ingredient_count"] = count.into();
        }
        format!("{json:#}\n")
    }
}

/// `"e1e1e1"`, `"#E1E1E1"` or a number.
fn color(json: &Value) -> Option<u32> {
    let rgb = match json {
        Value::String(hex) => {
            let hex = hex.trim_start_matches('#').trim_start_matches("0x");
            u32::from_str_radix(hex, 16).ok()?
        }
        number => u32::try_from(number.as_i64()? & 0xFF_FFFF).ok()?,
    };
    Some(rgb | OPAQUE)
}

fn defaults() -> impl Iterator<Item = (&'static str, Singularity)> {
    DEFAULTS.iter().map(|&(name, overlay, underlay, material)| {
        let kind = Singularity {
            id: format!("{MOD}:{name}"),
            name: format!("singularity.{MOD}.{name}"),
            overlay: overlay | OPAQUE,
            underlay: underlay | OPAQUE,
            ingredient: Value::from(material).to_string(),
            count: None,
            in_ultimate: true,
        };
        (name, kind)
    })
}

/// Reads the kinds from the config folder, writing the usual ones when there is no folder yet.
pub fn load(host: &dyn Host) {
    let files = host.config_files();
    let Ok(folder) = ConfigPath::new(FOLDER) else {
        return;
    };
    if matches!(files.stat(&folder), Ok(None)) {
        for (name, kind) in defaults() {
            if let Ok(path) = ConfigPath::new(&format!("{FOLDER}/{name}.json")) {
                let _ = files.write(&path, kind.write().as_bytes());
            }
        }
    }
    let mut read = Vec::new();
    let mut after: Option<String> = None;
    while let Ok(page) = files.list(&folder, after.as_deref(), 256) {
        let Some(last) = page.last() else {
            break;
        };
        after = Some(last.name.clone());
        for entry in &page {
            let Some(name) = entry.name.strip_suffix(".json") else {
                continue;
            };
            let kind = ConfigPath::new(&format!("{FOLDER}/{}", entry.name))
                .ok()
                .and_then(|path| files.read(&path).ok())
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|text| Singularity::read(&format!("{MOD}:{name}"), &text));
            read.extend(kind);
        }
    }
    *kinds() = read;
    recipes::forget();
}

/// The kinds as text, for the games of the server's players.
pub fn told() -> Vec<String> {
    let kinds = kinds();
    let words = kinds
        .iter()
        .flat_map(|kind| [kind.id.clone(), kind.write()]);
    words.collect()
}

pub fn hear(words: &[String]) {
    let (read, _) = words.as_chunks::<2>();
    let read: Vec<_> = read
        .iter()
        .filter_map(|[id, text]| Singularity::read(id, text))
        .collect();
    if *kinds() != read {
        *kinds() = read;
        recipes::forget();
    }
}

/// The kinds whose material exists in this game.
pub fn available(host: &dyn Host) -> Vec<Singularity> {
    if !config::get().singularities {
        return Vec::new();
    }
    let known = kinds().clone();
    let has_material = |kind: &Singularity| {
        let ingredient = host.recipe_ingredient(&kind.ingredient);
        matches!(ingredient, Ok(Some(found)) if !found.items.is_empty())
    };
    known.into_iter().filter(has_material).collect()
}

pub fn register(r: &mut dyn Registrar) {
    let item = r.item_key(ITEM);
    r.item_part(item, Named);
}

struct Named;

#[mod_api::horizon_part]
impl ItemPart for Named {
    fn item_name(&self, _: &dyn Host, event: &mut ItemNameEvent<'_>) {
        let kind = match Singularity::of(event.stack) {
            Some(kind) => Text::translate(kind.name, vec![]),
            None => Text::literal("Unknown"),
        };
        *event.name = Some(Text::translate(
            format!("item.{MOD}.singularity"),
            vec![kind],
        ));
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        if let Some(id) = event.stack.get(&IdComponent)
            && host.modifiers().shift()
        {
            let id = vec![Text::literal(id)];
            let line = Text::translate(format!("tooltip.{MOD}.singularity_id"), id);
            event.lines.push((line, 0x5555_55FF));
        }
    }
}

/// The colours of singularities, and of what shimmers in every colour.
pub fn tint(event: &mut ItemTintSourceEvent<'_>) {
    if event.source == RAINBOW {
        let time = TICKS.load(Ordering::Relaxed) % TURN;
        event.color = rules::rainbow(time as f32 / TURN as f32);
    } else if event.source == TINT {
        let overlay =
            matches!(event.config, Tag::Compound(config) if nbt::int(config, "index") == 1);
        event.color = match Singularity::of(event.stack) {
            Some(kind) if overlay => kind.overlay,
            Some(kind) => kind.underlay,
            None => u32::MAX,
        };
    }
}

/// The Ultimate Block's colour. Blocks are only drawn anew when their surroundings change, so the
/// colour goes by the place, not by the time.
pub struct Shimmer;

impl BlockTintSource for Shimmer {
    fn color(&self, _: &BlockState, _: &dyn BlockMetadata) -> u32 {
        rules::rainbow(0.0)
    }

    fn color_in_world(
        &self,
        _: &BlockState,
        _: &dyn BlockMetadata,
        _: &dyn BlockAndTintGetter,
        pos: [i32; 3],
    ) -> u32 {
        let along = pos.iter().fold(0_i32, |sum, axis| sum.wrapping_add(*axis));
        rules::rainbow(along.rem_euclid(24) as f32 / 24.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_say_what_the_defaults_say() {
        for (_, kind) in defaults() {
            assert_eq!(Singularity::read(&kind.id, &kind.write()), Some(kind));
        }
        assert_eq!(defaults().count(), 19);
    }

    #[test]
    fn a_pack_can_change_a_kind() {
        let text = r##"{"name": "Tets", "overlay_color": "#0a0B0c", "underlay_color": 255,
            "ingredient": "#c:ingots/tets", "ingredient_count": 64,
            "in_ultimate_singularity": false}"##;
        let kind = Singularity::read("extendedcrafting:tets", text).unwrap();
        assert_eq!((kind.overlay, kind.underlay), (0xFF0A_0B0C, 0xFF00_00FF));
        assert_eq!((kind.count, kind.in_ultimate), (Some(64), false));
        let off = text.replacen('{', r#"{"enabled": false,"#, 1);
        assert_eq!(Singularity::read("extendedcrafting:tets", &off), None);
        assert_eq!(Singularity::read("extendedcrafting:tets", "{"), None);
    }
}
