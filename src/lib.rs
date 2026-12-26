//! Extended Crafting for Horizon: a port of BlakeBr0's mod. Bigger crafting tables, machines that
//! craft by themselves, combination crafting, and singularities.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::serde_json::Value;
use mod_api::{
    BuildCreativeModeTabContentsEvent, ClientHost, ClientTickPostEvent, ComponentTypesEvent,
    ConditionError, ConfigLoadingEvent, ConfigReloadingEvent, DatapackSyncEvent, Flow, Hand, Hooks,
    HostSide, Identifier, InteractionResult, ItemTintSourceEvent, LoadCondition, PayloadId,
    PlayerLoggedInEvent, PlayerRef, RecipesReceivedEvent, RegisterBlockTintSourcesEvent,
    RegisterConfigsEvent, RegisterItemTintSourcesEvent, RegisterLoadConditionsEvent, Registrar,
    RegistrationContext, ScreenExclusionAreasEvent, ScreenRenderPostEvent, ServerAboutToStartEvent,
    ServerHost, ServerStoppedEvent, ServerTickEvent, TagsUpdateCause, TagsUpdatedEvent, ToClient,
    UseItemOnBlockEvent, UsePhase,
};

mod alternator;
mod compressor;
mod config;
mod core;
mod display;
mod fill;
mod gui;
mod handheld;
mod inventory;
mod looks;
mod machine;
mod nbt;
mod panel;
mod recipes;
mod rules;
mod saved;
mod singularity;
mod table;

const MOD: &str = "extendedcrafting";

fn id(name: &str) -> String {
    format!("{MOD}:{name}")
}

/// Blocks that answer a click, which the player's game has to know: it would go on to use what is
/// in the hand.
const ANSWERING: [&str; 16] = [
    "basic_table",
    "advanced_table",
    "elite_table",
    "ultimate_table",
    "basic_auto_table",
    "advanced_auto_table",
    "elite_auto_table",
    "ultimate_auto_table",
    "ender_crafter",
    "auto_ender_crafter",
    "flux_crafter",
    "auto_flux_crafter",
    "flux_alternator",
    "compressor",
    "crafting_core",
    "pedestal",
];

/// Set by a data reload: the singularities are to be read again.
static RELOADED: AtomicBool = AtomicBool::new(false);

/// Tells players' games which singularities the server has.
static SINGULARITIES: Mutex<Option<ToClient<Vec<String>>>> = Mutex::new(None);

fn tell_singularities(host: &mut dyn ServerHost, player: PlayerRef) {
    let kept = || SINGULARITIES.lock().unwrap_or_else(PoisonError::into_inner);
    // Not under the lock while it sends.
    let channel = kept().clone();
    if let Some(channel) = channel {
        let _ = channel.send(host, player, &singularity::told());
    }
}

/// `extendedcrafting:feature_flag`: whether the part of the mod a recipe is for is on.
struct FeatureFlag;

impl LoadCondition for FeatureFlag {
    fn test(&self, args: &Value) -> Result<bool, ConditionError> {
        let flag = args.get("flag").and_then(Value::as_str).unwrap_or_default();
        config::feature(flag).ok_or_else(|| ConditionError {
            message: format!("unknown feature flag '{flag}'"),
        })
    }
}

#[derive(Default)]
struct ExtendedCrafting;

#[mod_api::horizon_mod]
impl Hooks for ExtendedCrafting {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for kind in recipes::TYPES {
            r.register_recipe_type(kind);
        }
        for (name, kind) in recipes::SERIALIZERS {
            r.register_raw_recipe_serializer(name, kind);
        }
        table::register(r);
        alternator::register(r);
        machine::register(r);
        compressor::register(r);
        core::register(r);
        singularity::register(r);
        handheld::register(r);
        for (at, name) in ["basic", "advanced", "elite", "ultimate"]
            .iter()
            .enumerate()
        {
            for kind in ["table", "auto_table"] {
                let item = r.item_key(&id(&format!("{name}_{kind}")));
                r.item_part(item, handheld::Tier(at + 1));
            }
        }
        let channel = r
            .payload_handlers()
            .registrar("1")
            .play_to_client_typed::<Vec<String>>(PayloadId(id("singularities")), |words, _| {
                singularity::hear(&words);
                Ok(())
            });
        *SINGULARITIES.lock().unwrap_or_else(PoisonError::into_inner) = Some(channel);
    }

    fn component_types(&self, _: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        let types = [singularity::COMPONENT, handheld::MODE];
        event.types.extend(types.map(String::from));
    }

    fn register_configs(&self, _: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.extend(config::files());
    }

    fn config_loading(&self, _: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        config::read(event.config);
    }

    fn config_reloading(&self, _: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        if config::read(event.config) {
            recipes::forget();
        }
    }

    fn register_load_conditions(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterLoadConditionsEvent<'_>,
    ) {
        let name = Identifier::parse(&id("feature_flag")).expect("a valid name");
        event
            .conditions
            .register_handler(name, Arc::new(FeatureFlag))
            .expect("the name is this mod's");
    }

    fn server_about_to_start(&self, host: &mut dyn ServerHost, _: &mut ServerAboutToStartEvent) {
        singularity::load(host);
        looks::clear();
        alternator::clear();
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        recipes::forget();
        looks::clear();
        alternator::clear();
    }

    /// The game stops a mod that reads files or asks for players in here, so the next tick does.
    fn tags_updated(&self, _: HostSide<'_>, event: &mut TagsUpdatedEvent) {
        if let TagsUpdateCause::ServerDataLoad { reload: true } = event.cause {
            RELOADED.store(true, Ordering::Relaxed);
        }
        recipes::forget();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {
        if RELOADED.swap(false, Ordering::Relaxed) {
            singularity::load(host);
            for player in host.players().server_players() {
                tell_singularities(host, player);
            }
        }
    }

    fn client_tick_post(&self, _: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        singularity::tick();
    }

    fn recipes_received(&self, _: &mut dyn ClientHost, _: &mut RecipesReceivedEvent<'_>) {
        recipes::forget();
    }

    fn datapack_sync(&self, _: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        event.recipe_types.extend(recipes::TYPES.map(String::from));
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            tell_singularities(host, player);
        }
    }

    fn register_item_tint_sources(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterItemTintSourcesEvent<'_>,
    ) {
        let sources = [singularity::TINT, singularity::RAINBOW];
        event.sources.extend(sources.map(String::from));
    }

    fn item_tint_source(&self, _: &dyn ClientHost, event: &mut ItemTintSourceEvent<'_>) {
        singularity::tint(event);
    }

    fn register_block_tint_sources(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterBlockTintSourcesEvent<'_>,
    ) {
        let layer = Arc::new(singularity::Shimmer).into();
        event
            .sources
            .register(vec![layer], vec![id("the_ultimate_block")]);
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab == id("extendedcrafting") {
            let kinds = singularity::available(host);
            let stacks = kinds.iter().filter_map(|kind| kind.stack(host));
            event.items.extend(stacks);
        }
    }

    fn screen_render_post(&self, _: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        gui::point(event.screen.mouse);
    }

    fn screen_exclusion_areas(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenExclusionAreasEvent<'_>,
    ) {
        let menu = event.screen.menu.and_then(|menu| menu.strip_prefix(MOD));
        let Some(menu) = menu.and_then(|menu| menu.strip_prefix(':')) else {
            return;
        };
        let book = recipes::book(host, recipes::Side::Client);
        let lists = match menu {
            "flux_alternator" => false,
            "compressor" => !book.compressions.is_empty(),
            "crafting_core" => !book.combinations.is_empty(),
            _ => true,
        };
        if lists {
            let [x, y, width, height] = event.screen.rect;
            event.areas.push([x + width, y, panel::WIDTH + 6.0, height]);
        }
    }

    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Client(host) = host else {
            return Flow::Continue;
        };
        if event.phase != UsePhase::Block || click.hand != Hand::Main {
            return Flow::Continue;
        }
        let block = host
            .level(host.dimension())
            .and_then(|level| level.block(host, click.pos))
            .map(|block| block.id(host));
        let ours = block
            .as_deref()
            .and_then(|block| block.strip_prefix(MOD)?.strip_prefix(':'))
            .is_some_and(|name| ANSWERING.contains(&name));
        if !ours {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}
