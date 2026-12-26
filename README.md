# Extended Crafting for Horizon

A port of [Extended Crafting](https://github.com/BlakeBr0/ExtendedCrafting) by BlakeBr0 to
[Horizon](https://github.com/horizon-rust/horizon): crafting tables up to 9x9, tables and crafters that work by
themselves, combination crafting on pedestals, the Quantum Compressor and singularities.

The mod id, item ids, recipe types and recipe files are the original's, so recipes made for it work here. So do the
files in `config/extendedcrafting/singularities/`.

BlakeBr0 did not make this port and does not support it. See `NOTICE` and `LICENSE` (MIT).

## Recipes on the screens

JEI for Horizon can't show other mods' kinds of recipes. So each screen has a list beside it: hover for the
ingredients, click to lay them out from your inventory (Shift for as many as fit). What is missing is shown faintly in
the grid. Right-click the same recipe again to hide it.

## Differences from the original

- B2: a table's result is shown in its place but is no item in a slot. Click to take it, Shift-click to make as many
  as fit in your inventory.
- B3: recipes of the mod's own kinds are in the list above, not in JEI.
- B5: an automatic machine forgets its saved recipes when it is mined. The original keeps them on the item.
- B7: recipe results that leave more than fits in the grid drop the rest above the machine instead of losing it.
- B9: a compressor without a matching catalyst starts over. What the original does there was not checked in game.
- B10: comparators see an item on a pedestal or core one tick later.
- B13: the Ultimate Block's colour goes by its place in the world, because Horizon draws blocks only when they change.
- B15: the energy capacities can't be set in the config. The Recipe Maker's `useTags` option is missing, too.
- B16: the Recipe Maker writes the recipe to a chat line that copies it when clicked, and only in the data pack format.
- B17: a frame drops itself when mined. The original has no loot table for it.
- B1, B4, B6, B8, B11, B12, B14 (recipes, auto tables, Ender and Flux Crafters, compressor, floating items,
  singularities, handheld table): made to work as in the original, but not yet confirmed one by one in the game.
- B19: the ingots, nuggets, stars, metal blocks, handheld table and the metal of the machines were drawn anew, because
  the original's are recoloured Minecraft textures.
- B18: no CraftTweaker, Jade or guide book (Patchouli) support.

## State

0.1.1 is an early version, made with AI help (Claude). It was played for a short time in single player on Minecraft
26.4.1; not every machine was tried, and multiplayer was not. `PORT.md` lists what was checked and how. Please report
problems in this repository's issues.

The mod makes no energy: the machines need another mod that gives FE.

## Building

`cargo horizon-mod build --wasm` makes `target/horizon-mod/extendedcrafting.hmod`.
