//! The settings in `config/extendedcrafting-common.toml` and `-client.toml`, with the names and
//! defaults of the original.
use std::sync::{Mutex, PoisonError};

use mod_api::{Config, ConfigFile, ConfigKind};

use crate::MOD;

const COMMON: &str = "extendedcrafting-common.toml";
const CLIENT: &str = "extendedcrafting-client.toml";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub compressor_renderer: bool,
    pub handheld: bool,
    pub core: bool,
    pub core_rate: i32,
    pub tables: bool,
    pub auto_tables: bool,
    pub vanilla_recipes: bool,
    pub auto_time: i32,
    pub auto_rate: i32,
    pub auto_insert_rate: i32,
    pub compressor: bool,
    pub compressor_rate: i32,
    pub ender: bool,
    pub auto_ender: bool,
    pub ender_seconds: i32,
    pub effectiveness: f64,
    pub ender_insert_rate: i32,
    pub flux: bool,
    pub auto_flux: bool,
    pub flux_rate: i32,
    pub flux_insert_rate: i32,
    pub singularities: bool,
    pub singularity_count: i32,
    pub singularity_power: i32,
    pub singularity_recipes: bool,
    pub singularity_catalyst: String,
    pub ultimate_recipe: bool,
    pub recipe_maker: bool,
    pub recipe_maker_components: bool,
}

const DEFAULT: Settings = Settings {
    compressor_renderer: true,
    handheld: true,
    core: true,
    core_rate: 500,
    tables: true,
    auto_tables: true,
    vanilla_recipes: true,
    auto_time: 20,
    auto_rate: 500,
    auto_insert_rate: 100,
    compressor: true,
    compressor_rate: 5000,
    ender: true,
    auto_ender: true,
    ender_seconds: 60,
    effectiveness: 0.01,
    ender_insert_rate: 100,
    flux: true,
    auto_flux: true,
    flux_rate: 400,
    flux_insert_rate: 100,
    singularities: true,
    singularity_count: 10_000,
    singularity_power: 5_000_000,
    singularity_recipes: true,
    singularity_catalyst: String::new(),
    ultimate_recipe: true,
    recipe_maker: true,
    recipe_maker_components: true,
};

const CATALYST: &str = "extendedcrafting:ultimate_catalyst";

const COMMON_TEXT: &str = r#"#Settings for general things.
[General]
	#Should the Handheld Crafting Table be enabled?
	handheldWorkbench = true

#Settings for the Crafting Core.
["Combination Crafting"]
	enabled = true
	#How much FE/t combination recipes use when they don't say.
	powerRate = 500

#Settings for the Extended Crafting Tables.
["Table Crafting"]
	enabled = true
	autoTablesEnabled = true
	#Should the Basic Crafting Tables also make normal crafting recipes?
	useVanillaRecipes = true
	#How many ticks an auto table takes, times its tier.
	autoTableTimeRequired = 20
	autoTablePowerRate = 500
	autoTableInsertPowerRate = 100

#Settings for the Quantum Compressor.
["Quantum Compression"]
	enabled = true
	#How much FE/t compressor recipes use when they don't say.
	powerRate = 5000

#Settings for the Ender Crafter.
["Ender Crafting"]
	enabled = true
	autoCrafterEnabled = true
	#How many seconds recipes take when they don't say.
	defaultTimeRequired = 60
	#The share of the time each Ender Alternator saves.
	alternatorEffectiveness = 0.01
	autoCrafterInsertPowerRate = 100

#Settings for the Flux Crafter.
["Flux Crafting"]
	enabled = true
	autoCrafterEnabled = true
	#How much FE/t each Flux Alternator gives when a recipe doesn't say.
	defaultPowerRate = 400
	autoCrafterInsertPowerRate = 100

#Settings for Singularities. The kinds are the files in config/extendedcrafting/singularities/.
[Singularities]
	enabled = true
	defaultIngredientsRequired = 10000
	defaultPowerRequired = 5000000
	defaultRecipes = true
	defaultCatalyst = "extendedcrafting:ultimate_catalyst"
	ultimateSingularityRecipe = true

#Settings for the Recipe Maker.
["Recipe Maker"]
	enabled = true
	useDataComponents = true
"#;

const CLIENT_TEXT: &str = r#"#Client settings.
[General]
	#Should the Quantum Compressor show what it makes above it?
	enableCompressorRenderer = true
"#;

static SETTINGS: Mutex<Settings> = Mutex::new(DEFAULT);

pub fn get() -> Settings {
    SETTINGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn files() -> [Config; 2] {
    [
        Config::new(MOD, ConfigKind::Common, COMMON_TEXT).file(COMMON),
        Config::new(MOD, ConfigKind::Client, CLIENT_TEXT).file(CLIENT),
    ]
}

/// Takes a config the game read. Whether it was one of the mod's.
pub fn read(config: &ConfigFile) -> bool {
    if config.mod_id != MOD {
        return false;
    }
    let mut settings = SETTINGS.lock().unwrap_or_else(PoisonError::into_inner);
    if config.file.ends_with(CLIENT) {
        let shown = Toml(&config.text).flag("General", "enableCompressorRenderer", true);
        settings.compressor_renderer = shown;
    } else {
        let shown = settings.compressor_renderer;
        *settings = common(&config.text);
        settings.compressor_renderer = shown;
    }
    true
}

/// The few parts of TOML these files use: tables, and one value per line.
struct Toml<'a>(&'a str);

impl Toml<'_> {
    fn value(&self, table: &str, key: &str) -> Option<&str> {
        let mut inside = false;
        for line in self.0.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[') {
                let name = name.split(']').next()?;
                inside = name.trim().trim_matches('"') == table;
            } else if inside
                && let Some((name, value)) = line.split_once('=')
                && name.trim() == key
            {
                let value = value.trim();
                return Some(match value.strip_prefix('"') {
                    Some(text) => text.split('"').next()?,
                    None => value.split('#').next()?.trim(),
                });
            }
        }
        None
    }

    fn flag(&self, table: &str, key: &str, fallback: bool) -> bool {
        let value = self.value(table, key).and_then(|value| value.parse().ok());
        value.unwrap_or(fallback)
    }

    fn number(&self, table: &str, key: &str, least: i32, fallback: i32) -> i32 {
        self.value(table, key)
            .and_then(|value| value.replace('_', "").parse().ok())
            .map_or(fallback, |number: i32| number.max(least))
    }
}

fn common(text: &str) -> Settings {
    let toml = Toml(text);
    let d = DEFAULT;
    let (core, tables) = ("Combination Crafting", "Table Crafting");
    let (compressor, ender, flux) = ("Quantum Compression", "Ender Crafting", "Flux Crafting");
    let (kinds, maker) = ("Singularities", "Recipe Maker");
    let catalyst = toml.value(kinds, "defaultCatalyst").unwrap_or(CATALYST);
    Settings {
        compressor_renderer: d.compressor_renderer,
        handheld: toml.flag("General", "handheldWorkbench", d.handheld),
        core: toml.flag(core, "enabled", d.core),
        core_rate: toml.number(core, "powerRate", 0, d.core_rate),
        tables: toml.flag(tables, "enabled", d.tables),
        auto_tables: toml.flag(tables, "autoTablesEnabled", d.auto_tables),
        vanilla_recipes: toml.flag(tables, "useVanillaRecipes", d.vanilla_recipes),
        auto_time: toml.number(tables, "autoTableTimeRequired", 0, d.auto_time),
        auto_rate: toml.number(tables, "autoTablePowerRate", 0, d.auto_rate),
        auto_insert_rate: toml.number(tables, "autoTableInsertPowerRate", 0, d.auto_insert_rate),
        compressor: toml.flag(compressor, "enabled", d.compressor),
        compressor_rate: toml.number(compressor, "powerRate", 0, d.compressor_rate),
        ender: toml.flag(ender, "enabled", d.ender),
        auto_ender: toml.flag(ender, "autoCrafterEnabled", d.auto_ender),
        ender_seconds: toml.number(ender, "defaultTimeRequired", 1, d.ender_seconds),
        effectiveness: toml
            .value(ender, "alternatorEffectiveness")
            .and_then(|value| value.parse().ok())
            .filter(|share| (0.0..=1.0).contains(share))
            .unwrap_or(d.effectiveness),
        ender_insert_rate: toml.number(ender, "autoCrafterInsertPowerRate", 0, d.ender_insert_rate),
        flux: toml.flag(flux, "enabled", d.flux),
        auto_flux: toml.flag(flux, "autoCrafterEnabled", d.auto_flux),
        flux_rate: toml.number(flux, "defaultPowerRate", 0, d.flux_rate),
        flux_insert_rate: toml.number(flux, "autoCrafterInsertPowerRate", 0, d.flux_insert_rate),
        singularities: toml.flag(kinds, "enabled", d.singularities),
        singularity_count: toml.number(kinds, "defaultIngredientsRequired", 1, d.singularity_count),
        singularity_power: toml.number(kinds, "defaultPowerRequired", 0, d.singularity_power),
        singularity_recipes: toml.flag(kinds, "defaultRecipes", d.singularity_recipes),
        singularity_catalyst: catalyst.into(),
        ultimate_recipe: toml.flag(kinds, "ultimateSingularityRecipe", d.ultimate_recipe),
        recipe_maker: toml.flag(maker, "enabled", d.recipe_maker),
        recipe_maker_components: toml.flag(maker, "useDataComponents", d.recipe_maker_components),
    }
}

/// Whether the part of the mod a recipe's condition names is on. None for an unknown name.
pub fn feature(flag: &str) -> Option<bool> {
    let on = get();
    Some(match flag.strip_prefix("extendedcrafting:")? {
        "handheld_workbench" => on.handheld,
        "crafting_core" => on.core,
        "tables" => on.tables,
        "auto_tables" => on.auto_tables,
        "compressor" => on.compressor,
        "ender_crafter" => on.ender,
        "auto_ender_crafter" => on.auto_ender,
        "flux_crafter" => on.flux,
        "auto_flux_crafter" => on.auto_flux,
        "singularities" => on.singularities,
        "ultimate_singularity_recipe" => on.ultimate_recipe,
        "recipe_maker" => on.recipe_maker,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Settings {
        Settings {
            singularity_catalyst: CATALYST.into(),
            ..DEFAULT
        }
    }

    #[test]
    fn the_written_file_says_the_defaults() {
        assert_eq!(common(COMMON_TEXT), defaults());
        assert_eq!(common(""), defaults());
    }

    #[test]
    fn values_belong_to_their_table() {
        let text = "[\"Quantum Compression\"]\npowerRate = 9 #fast\n[Singularities]\n\
                    enabled=false\ndefaultCatalyst = \"minecraft:stick\"\n";
        let read = common(text);
        assert_eq!((read.compressor_rate, read.core_rate), (9, 500));
        assert!(!read.singularities && read.tables);
        assert_eq!(read.singularity_catalyst, "minecraft:stick");
    }

    #[test]
    fn nonsense_falls_back() {
        let text = "[\"Ender Crafting\"]\ndefaultTimeRequired = soon\n\
                    alternatorEffectiveness = 7\n[Singularities]\ndefaultIngredientsRequired = -4";
        let read = common(text);
        assert_eq!((read.ender_seconds, read.effectiveness), (60, 0.01));
        assert_eq!(read.singularity_count, 1);
    }
}
