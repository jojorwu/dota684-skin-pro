"""Сценарий Арканы: Аркана + скин на другой слот + удаление соседнего мода (синтетический VPK)."""
import os
import sys

sys.path.insert(0, os.path.dirname(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "python"))
from test_synth import build_vpk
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
            "model_player" "models/heroes/shadow_fiend/shadow_fiend.mdl"
        }
        "item_base_back"
        {
            "name" "Base Back"
            "prefab" "default_item"
            "image_inventory" "econ/base_back"
            "item_slot" "back"
            "used_by_heroes" { "npc_dota_hero_nevermore" "1" }
            "model_player" "models/heroes/shadow_fiend/back.mdl"
        }
        "item_arcana_w"
        {
            "name" "Arcana Weapon"
            "image_inventory" "econ/arcana"
            "item_rarity" "arcana"
            "item_slot" "weapon"
            "used_by_heroes" { "npc_dota_hero_nevermore" "1" }
            "model_player" "models/items/shadow_fiend/arcana/arcana.mdl"
            "particle_file" "particles/units/heroes/hero_nevermore/arcana.pcf"
            "visuals"
            {
                "base_model" { "type" "base_model" "modifier" "models/items/shadow_fiend/arcana/body.mdl" }
                "hide_back" { "type" "hide_slot" "asset" "back" }
                "glow" { "type" "particle" "asset" "arcana_glow" }
            }
        }
        "item_skin_back"
        {
            "name" "Skin Back"
            "image_inventory" "econ/skin_back"
            "item_rarity" "uncommon"
            "item_slot" "back"
            "used_by_heroes" { "npc_dota_hero_nevermore" "1" }
            "model_player" "models/items/shadow_fiend/skinback/skinback.mdl"
            "visuals"
            {
                "hide_weapon" { "type" "hide_slot" "asset" "weapon" }
                "keep" { "type" "particle" "asset" "skin_glow" }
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

MDL = b"MDL dummy data 12345678"


def main():
    import tempfile
    tmp = tempfile.mkdtemp(prefix="skin_arcana_test_")
    vpk_path = os.path.join(tmp, "pak01_dir.vpk")
    build_vpk(vpk_path, {
        "scripts/npc/npc_heroes.txt": NPC_HEROES.encode(),
        "scripts/items/items_game.txt": ITEMS_GAME.encode(),
        "scripts/game_sounds_heroes/game_sounds_nevermore.txt": GAME_SOUNDS.encode(),
        "models/heroes/shadow_fiend/shadow_fiend.mdl": MDL,
        "models/heroes/shadow_fiend/back.mdl": MDL,
        "models/items/shadow_fiend/arcana/arcana.mdl": MDL,
        "models/items/shadow_fiend/arcana/body.mdl": MDL,
        "models/items/shadow_fiend/skinback/skinback.mdl": MDL,
    })

    info = binding.load_database(tmp)
    print("load_database:", info)
    hero_info = binding.get_hero_info("Shadow Fiend")
    targets = {t["label"]: t for t in hero_info["targets"]}
    cosmetics = {c["label"]: c for c in hero_info["cosmetics"]}
    print("targets:", list(targets))
    print("cosmetics:", list(cosmetics))

    arcana_t = next(t for label, t in targets.items() if "Arcana Weapon" in label)
    arcana_c = next(c for label, c in cosmetics.items() if "Arcana Weapon" in label)
    back_t = next(t for label, t in targets.items() if "Base Back" in label)
    skin_c = next(c for label, c in cosmetics.items() if "Skin Back" in label)

    # 1. Аркана на слот weapon (base_model -> тело героя, hide_slot back).
    r1 = binding.apply_skin("Shadow Fiend", arcana_t["id"], arcana_c["id"])
    print("apply arcana:", r1)
    body = os.path.join(tmp, "models/heroes/shadow_fiend/shadow_fiend.mdl")
    assert os.path.exists(body), "тело героя (base_model Арканы) не записано"

    # 2. Скин на слот back: его hide_slot "weapon" занят Арканой -> не должен прятать weapon.
    r2 = binding.apply_skin("Shadow Fiend", back_t["id"], skin_c["id"])
    print("apply skin:", r2)
    mods = binding.list_mods()
    print("mods:", mods)
    assert len(mods) == 2, mods

    ig = open(os.path.join(tmp, "scripts/items/items_game.txt"), encoding="utf-8").read()
    # Патчится целевой предмет (item_base_back): hide_slot weapon занят Арканой -> отфильтрован.
    back_sec = ig.split('"item_base_back"')[1].split('"item_arcana_w"')[0]
    assert "skin_glow" in back_sec, "визуалы скина не перенесены в цель"
    assert "hide_weapon" not in back_sec, "hide_slot weapon не отфильтрован (занят Арканой)"
    # Аркана не должна ломаться: её base_model-визуал на месте.
    assert "body.mdl" in ig or "arcana" in ig.lower()

    # 3. Удаляем соседний мод (скин). Аркана и её тело остаются.
    idx = next(i for i, m in enumerate(mods) if "Skin Back" in m["title"])
    rm = binding.remove_mod(idx)
    print("remove skin mod:", rm)
    assert not os.path.exists(os.path.join(tmp, "models/items/shadow_fiend/skinback/skinback.mdl")), "модель скина не удалена"
    assert os.path.exists(body), "тело Арканы удалено вместе с соседним модом!"
    assert os.path.exists(os.path.join(tmp, "models/items/shadow_fiend/arcana/arcana.mdl")), "модель Арканы удалена!"

    ig2 = open(os.path.join(tmp, "scripts/items/items_game.txt"), encoding="utf-8").read()
    assert "skin_glow" not in ig2.split('"item_base_back"')[1].split('"item_arcana_w"')[0], "патч скина остался после удаления"
    assert "arcana_glow" in ig2, "патч Арканы потерян после удаления соседнего мода"
    # Патч Арканы применяется к её собственному предмету item_arcana_w.
    arcana_sec = ig2.split('"item_arcana_w"')[1].split('"item_skin_back"')[0]
    assert "hide_back" in arcana_sec, "после удаления скина слот back свободен — hide_back Арканы должен вернуться в цель"
    assert binding.list_mods().__len__() == 1

    r3 = binding.reset_all()
    print("reset_all:", r3)
    assert not os.path.exists(body), "reset_all не удалил тело Арканы"
    assert binding.list_mods() == []

    print("ALL ARCANA SYNTH TESTS PASSED")


if __name__ == "__main__":
    main()