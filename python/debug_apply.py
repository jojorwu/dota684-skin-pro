"""Диагностика apply/reset без UI.
Запуск: python python/debug_apply.py <dota_dir> [hero] [source_id] [target_id]
Без аргументов: только load+list+проверка файлов.
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import binding

DOTA = r"D:\games\dota classik\dotaclassic684\dota"


def check_files(reg_dir):
    """Проверяет, какие файлы из installed_mods.json реально лежат на диске."""
    path = os.path.join(reg_dir, "installed_mods.json")
    if not os.path.exists(path):
        print("реестра нет")
        return
    reg = json.load(open(path, encoding="utf-8"))
    missing = present = 0
    for key, val in reg.items():
        files = val if isinstance(val, list) else val.get("files", [])
        for f in files:
            p = os.path.join(reg_dir, *f.split("/"))
            if os.path.exists(p):
                present += 1
            else:
                missing += 1
                print(f"  НЕТ НА ДИСКЕ: {key}: {f}")
    print(f"файлов на диске: {present}, пропало: {missing}, модов в реестре: {len(reg)}")


def main():
    dota = sys.argv[1] if len(sys.argv) > 1 else DOTA
    print(f"dota dir: {dota}")
    info = binding.load_database(dota)
    print("load:", info)
    check_files(dota)
    mods = binding.list_mods()
    print(f"модов в UI-списке: {len(mods)}")
    for m in mods:
        print(" -", m["title"], m["files"])

    if len(sys.argv) >= 5:
        hero, src, tgt = sys.argv[2], sys.argv[3], sys.argv[4]
        info_hero = binding.get_hero_info(hero)
        ids = {t["id"] for t in info_hero["targets"]}
        cids = {c["id"] for c in info_hero["cosmetics"]}
        if tgt not in ids:
            print("target_id не найден, примеры:", sorted(ids)[:5])
            return
        if src not in cids:
            print("source_id не найден, примеры:", sorted(cids)[:5])
            return
        res = binding.apply_skin(hero, tgt, src)
        print("apply:", res)
        check_files(dota)
        mods = binding.list_mods()
        print("модов после apply:", len(mods))
        print("reset:", binding.reset_all())
        check_files(dota)


if __name__ == "__main__":
    main()