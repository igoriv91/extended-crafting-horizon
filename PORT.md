# Port: Extended Crafting

- Original: Extended Crafting 26.1.2-8.0.3, NeoForge, Minecraft 26.1.2, https://github.com/BlakeBr0/ExtendedCrafting
- Licence: MIT / MIT -> publishable
- Horizon pin: ee172b7b26ebc080a62d0914363e5e3c4de68c84
- Shape: wasm
- Scope of this version: the whole mod except the integrations in B18.

## Behaviour

Evidence: `observed:` `data:` `docs:` `author:` `vanilla:` `assumed:`. Here `author:` is the author's own MIT source,
which was read before this port was written; nothing was observed in the original game.
Status: `coded` (written, nothing shows the game calls it), `done` (a test fires its hook, or it was played),
`adapted` (differs from the original, or may), `dropped` (left out on purpose).
Igor played 0.1.0 for a short time on 0342a42 and found it working in essence. Which rows that covers was not recorded,
so none is marked `done`.

| ID | Behaviour | Evidence | Horizon home | Proof | Status |
|---|---|---|---|---|---|
| B1 | Recipe types and JSON of tables, combination, compressor, ender and flux crafting; patterns anywhere in the grid and mirrored; loose ingredients in any order | author: MIT source, commit 6f3991e | `recipes.rs`, `rules.rs` | `rule:a_pattern_works_anywhere_and_mirrored` `rule:a_full_9x9_works` `rule:loose_ingredients_find_their_places` | coded |
| B2 | Tables 3x3 to 9x9 show and give the result, with Shift for as many as fit; the basic one also makes normal recipes | author: MIT source, commit 6f3991e | `table.rs`, menu button | `rule:recipes_go_to_the_table_they_fit` | adapted |
| B3 | Recipes can be looked up and laid out | docs: the original's JEI categories (`jei.category.*` in its lang file) | `panel.rs`, `fill.rs` | `rule:nothing_appears_or_vanishes` `rule:a_press_finds_its_recipe` | adapted |
| B4 | Auto tables: 500 FE/t, 20 ticks per tier, stop button, 500k to 4M FE | author: MIT source, commit 6f3991e | `machine.rs`, block entity tick |  | coded |
| B5 | Automatic machines remember 3 recipes and pull their items from the inventory above, 100 FE each | author: MIT source, commit 6f3991e | `saved.rs`, `machine.rs` | `rule:the_feeder_fills_empty_slots_first` `rule:a_second_press_lets_go` | adapted |
| B6 | Ender Crafter: 60 s less 1% per alternator within 3 blocks. Flux Crafter: every charged alternator adds its FE/t | author: MIT source, commit 6f3991e | `machine.rs`, `alternator.rs` | `rule:alternators_save_a_percent_each` | coded |
| B7 | Containers left by ingredients stay in the grid | author: MIT source, commit 6f3991e | `recipes.rs` `use_up` |  | adapted |
| B8 | Compressor takes one material, by default only as many as needed, and packs it with 10M FE of buffer; eject and limit buttons | author: MIT source, commit 6f3991e | `compressor.rs` | `rule:it_takes_what_it_needs_and_gives_it_back` | coded |
| B9 | Compressor without its catalyst loses its progress | assumed: not seen in the original | `compressor.rs` |  | adapted |
| B10 | Crafting Core joins the items on pedestals within 3 blocks at its height, 5M FE; click its top to put or take the item; comparators see items | author: MIT source, commit 6f3991e | `core.rs` | `rule:a_combination_needs_exactly_its_items` | adapted |
| B11 | Items turn above pedestals, core and compressor; particles while they work | author: MIT source, commit 6f3991e | `display.rs`, `core.rs` |  | coded |
| B12 | Singularities: 19 kinds from config files, hidden without their material, 10,000 items and 5M FE each; Ultimate Singularity from all | author: MIT source, commit 6f3991e | `singularity.rs` | `rule:files_say_what_the_defaults_say` `rule:a_pack_can_change_a_kind` | coded |
| B13 | Ultimate items and block shimmer in every colour | author: MIT source, commit 6f3991e | `singularity.rs` tint sources | `rule:the_rainbow_goes_around` | adapted |
| B14 | Handheld Crafting Table opens a normal crafting grid | author: MIT source, commit 6f3991e | `handheld.rs` |  | coded |
| B15 | Settings with the original names and defaults; recipes of parts that are off go away | author: MIT source, commit 6f3991e | `config.rs`, load condition | `rule:the_written_file_says_the_defaults` | adapted |
| B16 | Recipe Maker writes the recipe in a grid; sneak and use to change its mode | author: MIT source, commit 6f3991e | `handheld.rs` | `rule:a_grid_becomes_a_pattern` | adapted |
| B17 | Blocks, items, textures, recipes, tags and loot of the original | data: 29 blocks, 42 items, copied by `tools/import_assets.py` | `data/`, `assets/` |  | adapted |
| B18 | CraftTweaker, Jade and guide book support | author: MIT source, commit 6f3991e | none |  | dropped |
| B19 | Looks of the ingots, nuggets, stars, metal blocks, handheld table and machine casings | data: textures, which recolour Minecraft's and may not be published | `tools/art.py` |  | adapted |

## Libraries

| Library | What this mod uses from it | Decision and reason |
|---|---|---|
| Cucumber | Energy bar and button textures, item tint sources, recipe conditions | Folded in: small, and nothing else on Horizon needs it |

## API gaps

| Rows | What is missing | Counterpart in NeoForge or Fabric | Request |
|---|---|---|---|
| B3 | JEI for Horizon has a fixed set of categories | `IModPlugin.registerCategories` | not sent |
| B15 | An energy buffer's capacity is fixed when it is registered, before settings are known to change | `EnergyStorage` made per block entity | not sent |

## Compatibility

Only builds that were checked.

| Build | `check` and `fits` | Tests | Played |
|---|---|---|---|
| ee172b7 | pass | 37 pass | no |
| 0342a42 | `fits` pass | not run on it | 2026-12-26: works in essence, in single player. Before that: refused at start, `sounds` must name a block; fixed. Then the game stopped the mod for reading files in `tags_updated`; fixed |

## Debt

| What | What goes wrong if nobody returns to it |
|---|---|
| The Ender Crafter's `crafting_time` field name comes from memory, `craftingTime` works too | A pack's recipe with another name takes the default 60 seconds |
| The machines were not played one by one | Screens, drawing and energy may be wrong in ways tests can't see |
