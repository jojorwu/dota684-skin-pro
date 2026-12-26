"""Синтетический VPK + сквозной тест API (без реальной Dota)."""
import json
import os
import struct
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "python"))
import binding

NPC_HEROES = """"DOTAHeroes"
{
    "npc_dota_hero_nevermore"
    {
        "Model"        "models/heroes/shadow_fiend/shadow_fiend.mdl"
        "ParticleFile" "particles/units/heroes/hero_nevermore/nevermore_base_attack.pcf"
        "GameSoundsFile" "scripts/game_sounds_heroes/game_sounds_nevermore.txt"
    }
}
"""

ITEMS_GAME = """"items_game"
{
    "items"
    {
        "item_base_weapon"
        {
            "name" "Base Weapon"
            "prefab" "default_item"
            "image_inventory" "econ/base"
            "item_slot" "weapon"
            "used_by_heroes" { "npc_dota_hero_nevermore" "1" }
            "model_player" "models/items/shadow_fiend/base/base.mdl"
        }
        "item_arcana_skin"
        {
            "name" "Arcana Skin"
            "image_inventory" "econ/arcana"
            "item_rarity" "arcana"
            "item_slot" "weapon"
            "model_player" "models/items/shadow_fiend/arcana/arcana.mdl"
            "particle_file" "particles/units/heroes/hero_nevermore/arcana.pcf"
            "used_by_heroes" { "npc_dota_hero_nevermore" "1" }
            "visuals"
            {
                "attached_particlesystem_1" { "system" "arcana_glow" }
                "attack_actor" { "type" "particle" "asset" "nevermore_base_attack" "modifier" "arcana_attack" }
                "attack_sound" { "type" "sound" "asset" "nevermore_base_attack" "modifier" "arcana_attack" }
            }
        }
    }
}
"""

GAME_SOUNDS = """// generic
"nevermore_base_attack"
{
    "attack" { "sound" "hero_nevermore.attack.original" }
}
"arcana_attack"
{
    "attack" { "sound" "hero_nevermore.attack.arcana" }
}
"""

MODEL_DUMMY = b"MDL dummy data 12345678"


def build_vpk(path, files: dict):
    """files: rel_path -> bytes. Отступы записываем абсолютные."""
    entries_vdf = ["{\n\t\"files\"\n\t{"]
    blobs = []
    offset = 16 + 0  # placeholder, пересчитаем после tree_size
    # Сначала строим дерево с временными смещениями, потом заполняем.
    offsets = {}
    cur = 0
    data_parts = []
    for rel, data in files.items():
        offsets[rel] = cur
        data_parts.append(data)
        cur += len(data)
    data_start = 16 + 1  # tree_size ещё неизвестен; пересчитаем ниже
    # Собираем tree с плейсхолдерами фиксированной длины не выйдет —
    # проще: считаем tree_size после сборки, потом переписываем offset = data_start + rel_off.
    def make_tree(ds):
        lines = ["{\n\t\"files\"\n\t{"]
        for rel, data in files.items():
            lines.append(f"\t\t\"{rel}\"")
            lines.append("\t\t{")
            lines.append(f"\t\t\t\"path\" \"{rel}\"")
            lines.append(f"\t\t\t\"offset\" \"{ds + offsets[rel]}\"")
            lines.append(f"\t\t\t\"length\" \"{len(data)}\"")
            lines.append("\t\t}")
        lines.append("\t}")
        lines.append("}")
        return "\n".join(lines).encode("utf-8")

    # Итеративно: tree_size зависит от data_start, data_start зависит от tree_size.
    ds = 0
    for _ in range(5):
        tree = make_tree(ds)
        ds = 16 + len(tree)
    tree = make_tree(ds)
    tree_size = len(tree)
    filedata_size = sum(len(d) for d in files.values())
    with open(path, "wb") as f:
        f.write(b"PK20")
        f.write(struct.pack("<I", 1))
        f.write(struct.pack("<I", tree_size))
        f.write(struct.pack("<I", filedata_size))
        f.write(tree)
        for data in files.values():
            f.write(data)


def main():
    tmp = tempfile.mkdtemp(prefix="skin_test_")
    vpk_path = os.path.join(tmp, "pak01_dir.vpk")
    build_vpk(vpk_path, {
        "scripts/npc/npc_heroes.txt": NPC_HEROES.encode(),
        "scripts/items/items_game.txt": ITEMS_GAME.encode(),
        "scripts/game_sounds_heroes/game_sounds_nevermore.txt": GAME_SOUNDS.encode(),
        "models/items/shadow_fiend/base/base.mdl": MODEL_DUMMY,
        "models/items/shadow_fiend/arcana/arcana.mdl": MODEL_DUMMY,
    })

    info = binding.load_database(tmp)
    print("load_database:", info)
    heroes = binding.get_heroes()
    print("heroes:", heroes)
    assert heroes == ["Shadow Fiend"], heroes

    hero_info = binding.get_hero_info("Shadow Fiend")
    print("targets:", [t["label"] for t in hero_info["targets"]])
    print("cosmetics:", [c["label"] for c in hero_info["cosmetics"]])
    assert any(t["label"].startswith("(БАЗА)") for t in hero_info["targets"])
    assert hero_info["cosmetics"][0]["label"] == "Arcana Skin [weapon]"

    target = next(t for t in hero_info["targets"] if t["label"].startswith("(БАЗА)"))
    source = hero_info["cosmetics"][0]
    res = binding.apply_skin("Shadow Fiend", target["id"], source["id"])
    print("apply_skin:", res)
    assert res["models"] >= 1

    # Проверки-written files
    assert os.path.exists(os.path.join(tmp, "models/items/shadow_fiend/base/base.mdl"))
    assert os.path.exists(os.path.join(tmp, "scripts/items/items_game.txt"))
    patched_ig = open(os.path.join(tmp, "scripts/items/items_game.txt"), encoding="utf-8").read()
    assert "arcana_glow" in patched_ig, "visuals не перенесены"
    assert "arcana.pcf" in patched_ig
    assert "econ/arcana" in patched_ig and "econ/base" not in patched_ig, "метаданные предмета не перенесены"
    # Звуки
    snd = open(os.path.join(tmp, "scripts/game_sounds_heroes/game_sounds_nevermore.txt"), encoding="utf-8").read()
    assert "arcana" in snd, "звуки не пропатчены"
    assert "original" not in snd

    mods = binding.list_mods()
    print("mods:", mods)
    assert len(mods) == 1

    rm = binding.remove_mod(0)
    print("remove_mod:", rm)
    assert not os.path.exists(os.path.join(tmp, "models/items/shadow_fiend/base/base.mdl"))
    assert binding.list_mods() == []

    #重置 test: снова apply и reset_all
    binding.apply_skin("Shadow Fiend", target["id"], source["id"])
    r = binding.reset_all()
    print("reset_all:", r)
    assert r["deleted"] >= 1

    print("ALL SYNTH TESTS PASSED")


if __name__ == "__main__":
    main()
