"""Rebuild data/ and assets/ from checkouts of Extended Crafting and Cucumber (both MIT, BlakeBr0).

Textures the original made from Minecraft's are replaced by the drawings in art.py, which need Pillow.

Usage: python -I tools/import_assets.py <ExtendedCrafting checkout> <Cucumber checkout>
"""
import json
import pathlib
import shutil
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import art  # noqa: E402

ID = "extendedcrafting"
source = pathlib.Path(sys.argv[1]) / "src/main/resources"
cucumber = pathlib.Path(sys.argv[2]) / "src/main/resources"
DATA, ASSETS = ROOT / "data", ROOT / "assets"


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


for folder in (DATA, ASSETS):
    shutil.rmtree(folder, ignore_errors=True)
mine = source / "assets" / ID
for folder in ("blockstates", "models", "items", "textures/block", "textures/item"):
    shutil.copytree(mine / folder, ASSETS / ID / folder)
for name in ("models/item/guide_book.json", "items/guide_book.json", "textures/item/guide_book.png"):
    (ASSETS / ID / name).unlink(missing_ok=True)

# Screens are drawn from GUI sprites.
sprites = ASSETS / ID / "textures/gui/sprites"
sprites.mkdir(parents=True)
for image in (mine / "textures/gui").glob("*.png"):
    shutil.copy(image, sprites / image.name)
shutil.copy(cucumber / "assets/cucumber/textures/gui/widgets.png", sprites / "energy.png")

# The original recoloured Minecraft's metals, stars and crafting table: here they are drawn anew.
METALS = ["ender_ingot", "enhanced_ender_ingot", "redstone_ingot", "enhanced_redstone_ingot", "black_iron", "crystaltine",
          "the_ultimate"]
block_art, item_art = (ASSETS / ID / "textures" / kind for kind in ("block", "item"))
shades = {metal: art.ramp(art.first(block_art / f"{metal}_block.png")) for metal in METALS}
for name in ("advanced_table_top", "auto_table_side", "basic_table_top", "compressor_front", "compressor_top",
             "crafting_core_side", "crafting_core_top", "elite_table_top", "table_side", "ultimate_table_top"):
    art.replate(block_art / f"{name}.png", art.grey, shades["black_iron"])
for path in [item_art / "black_iron_slate.png", *item_art.glob("*_catalyst.png"), *item_art.glob("*_component.png")]:
    art.replate(path, art.grey, shades["black_iron"])
for metal, kind in (("ender_ingot", "ender"), ("redstone_ingot", "flux")):
    colours = set(art.first(block_art / f"{metal}_block.png").getdata())
    for name in ("alternator_base_side", "alternator_base_top", "crafter_side"):
        art.replate(block_art / f"{kind}_{name}.png", colours.__contains__, shades[metal])
    art.replate(block_art / f"auto_{kind}_crafter_side.png", colours.__contains__, shades[metal])
for metal in METALS:
    art.panel(shades[metal]).save(block_art / f"{metal}_block.png")
    art.reshape(item_art / f"{metal.removesuffix('_ingot')}_ingot.png", art.INGOT)
    art.reshape(item_art / f"{metal.removesuffix('_ingot')}_nugget.png", art.NUGGET)
for name in ("ender_star", "flux_star"):
    art.reshape(item_art / f"{name}.png", art.STAR)
art.board(item_art / "handheld_table.png")

# Tint sources of this mod in place of Cucumber's.
for path in (ASSETS / ID / "items").glob("*.json"):
    text = path.read_text(encoding="utf-8").replace("cucumber:item_colors", f"{ID}:singularity")
    path.write_text(text.rstrip() + "\n", encoding="utf-8", newline="\n")

DROPPED = ("book.", "config.jade.", "item.extendedcrafting.guide_book")
for path in (mine / "lang").glob("*.json"):
    lang = {k: v for k, v in read(path).items() if not k.startswith(DROPPED)}
    write(ASSETS / ID / "lang" / path.name, lang)

for path in (source / "data").rglob("*.json"):
    where = path.relative_to(source / "data")
    if "patchouli_books" in where.parts or path.stem == "guide_book":
        continue
    text = path.read_text(encoding="utf-8-sig").replace("cucumber:feature_flag", f"{ID}:feature_flag")
    write(DATA / where, json.loads(text))

LEG = [[3, 2, 3, 5, 10, 5], [11, 2, 11, 13, 10, 13], [11, 2, 3, 13, 10, 5], [3, 2, 11, 5, 10, 13]]
TABLE = [[2, 0, 2, 14, 2, 14], *LEG, [0, 10, 0, 16, 16, 16]]
AUTO = [*TABLE, [4, 2, 4, 12, 10, 12]]
PEDESTAL = [[3, 2, 3, 13, 14, 13], [1, 0, 1, 15, 2, 15], [2, 14, 2, 14, 16, 14]]
CORE = [[2, 0, 2, 14, 2, 14], [0, 2, 0, 16, 5, 16], [1, 5, 1, 15, 6, 15], [0, 6, 0, 16, 12, 16],
        [1, 12, 1, 15, 13, 15], [0, 13, 0, 16, 16, 16]]
FRAME = [[2, 2, 2, 14, 14, 14], [0, 0, 0, 16, 3, 3], [0, 13, 0, 16, 16, 3], [0, 13, 13, 16, 16, 16],
         [0, 0, 13, 16, 3, 16], [0, 3, 0, 3, 13, 3], [0, 3, 13, 3, 13, 16], [13, 3, 13, 16, 13, 16],
         [13, 3, 0, 16, 13, 3], [0, 0, 3, 3, 3, 13], [0, 13, 3, 3, 16, 13], [13, 13, 3, 16, 16, 13],
         [13, 0, 3, 16, 3, 13]]
ALTERNATOR = {
    "down": [[0, 10, 0, 16, 16, 16], [4, 0, 4, 12, 10, 12]],
    "up": [[0, 0, 0, 16, 6, 16], [4, 6, 4, 12, 16, 12]],
    "north": [[0, 0, 10, 16, 16, 16], [4, 4, 0, 12, 12, 10]],
    "south": [[0, 0, 0, 16, 16, 6], [4, 4, 6, 12, 12, 16]],
    "east": [[0, 0, 0, 6, 16, 16], [6, 4, 4, 16, 12, 12]],
    "west": [[10, 0, 0, 16, 16, 16], [0, 4, 4, 10, 12, 12]],
}
SHAPES = {"frame": FRAME, "pedestal": PEDESTAL, "crafting_core": CORE}
for tier in ("basic", "advanced", "elite", "ultimate"):
    SHAPES[f"{tier}_table"], SHAPES[f"{tier}_auto_table"] = TABLE, AUTO
UNCOMMON = {"enhanced_redstone", "enhanced_ender", "crystaltine"}


def boxes(shape):
    return [[side / 16 for side in box] for box in shape]


def rarity(name):
    if name.startswith("the_ultimate_"):
        return "epic"
    shiny = name.startswith(("flux_star", "ender_star", "nether_star"))
    return "uncommon" if shiny or any(name.startswith(kind + "_") for kind in UNCOMMON) else None


def components(name):
    found = {}
    if rarity(name):
        found["minecraft:rarity"] = rarity(name)
    if name in ("flux_star", "ender_star"):
        found["minecraft:enchantment_glint_override"] = True
    return found


blocks = sorted(p.stem for p in (ASSETS / ID / "blockstates").glob("*.json"))
for name in blocks:
    crafter = "crafter" in name
    block = {
        "template": "minecraft:iron_block",
        "properties": {
            "hardness": 6.0 if crafter else 5.0,
            "explosion_resistance": 12.0 if crafter else 10.0,
            "sounds": "minecraft:stone" if name == "frame" else "minecraft:iron_block",
            "requires_tool": True,
        },
    }
    if name in SHAPES or "alternator" in name:
        block["properties"]["occludes"] = False
    if name in SHAPES:
        block["shapes"] = {"default": boxes(SHAPES[name])}
    if "alternator" in name:
        block["state_properties"] = {"facing": {"type": "enum", "values": list(ALTERNATOR)}}
        block["shapes"] = {
            "properties": ["facing"],
            "values": {way: boxes(shape) for way, shape in ALTERNATOR.items()},
        }
    if name in ("compressor", "ender_crafter", "auto_ender_crafter", "flux_crafter", "auto_flux_crafter"):
        states = (ASSETS / ID / "blockstates" / f"{name}.json").read_text(encoding="utf-8")
        if "facing" in states:
            block["state_properties"] = {
                "facing": {"type": "enum", "values": ["north", "south", "west", "east"]}
            }
    if components(name):
        block["components"] = components(name)
    write(DATA / ID / "horizon/block" / f"{name}.json", block)
    table = DATA / ID / "loot_table/blocks" / f"{name}.json"
    if not table.exists():  # the original has none for the frame, which would be lost when mined
        text = (table.parent / "basic_table.json").read_text(encoding="utf-8")
        write(table, json.loads(text.replace("basic_table", name)))

ONE = {"handheld_table", "recipe_maker"}
items = sorted(p.stem for p in (ASSETS / ID / "items").glob("*.json") if p.stem not in blocks)
for name in items:
    item = {"template": "minecraft:paper"}
    if name in ONE:
        item["max_stack_size"] = 1
    found = components(name)
    if "minecraft:rarity" in found:
        item["rarity"] = found.pop("minecraft:rarity")
    if found:
        item["components"] = found
    write(DATA / ID / "horizon/item" / f"{name}.json", item)

MENUS = {"crafting_core": (1, 14, []), "flux_alternator": (1, 4, []), "compressor": (3, 16, [0]),
         "ender_crafter": (10, 14, [9]), "flux_crafter": (10, 14, [9]),
         "auto_ender_crafter": (10, 14, [9]), "auto_flux_crafter": (10, 14, [9])}
for size, tier in zip((3, 5, 7, 9), ("basic", "advanced", "elite", "ultimate")):
    grid = size * size
    MENUS[f"{tier}_table"] = (grid, 1, [])
    MENUS[f"{tier}_auto_table"] = (grid + 1, 14, [grid])
for name, (slots, data, results) in MENUS.items():
    write(DATA / ID / "horizon/menu" / f"{name}.json", {"slots": slots, "data_slots": data, "results": results})

order = [*blocks, *items]
order.remove("singularity")  # its stacks are added in code, one per kind
write(DATA / ID / "horizon/creative_tab" / f"{ID}.json",
      {"title": "Extended Crafting", "icon": f"{ID}:crystaltine_block", "items": [f"{ID}:{n}" for n in order]})
write(ASSETS / ID / "jei_horizon/transfer_targets.json",
      {"targets": [{"menu": f"{ID}:basic_table", "categories": ["minecraft:crafting"]}]})
print(len(blocks), "blocks,", len(items), "items")

# Other packs fill these tags too, and one missing entry would throw the whole tag away.
for path in (DATA / "minecraft/tags").rglob("*.json"):
    tag = json.loads(path.read_text(encoding="utf-8"))
    tag["values"] = [{"id": entry, "required": False} if isinstance(entry, str) else entry
                     for entry in tag["values"]]
    write(path, tag)

# Horizon has no such loot function, and would refuse the table: the block would drop nothing.
def known(functions):
    return [f for f in functions if f["function"] != f"{ID}:save_recipe_storage"]


def strip(node):
    if isinstance(node, list):
        return [strip(entry) for entry in node]
    if not isinstance(node, dict):
        return node
    node = {key: strip(known(value) if key == "functions" else value) for key, value in node.items()}
    if node.get("functions") == []:
        del node["functions"]
    # Minecraft 26.4 reads one `condition` with a `type`; the older list is ignored and the block drops nothing.
    conditions = node.pop("conditions", None)
    if conditions:
        node["condition"] = {"type": conditions[0]["condition"]}
    if "rolls" in node:
        node.pop("name", None)
    return node


for path in (DATA / ID / "loot_table").rglob("*.json"):
    write(path, strip(json.loads(path.read_text(encoding="utf-8"))))
