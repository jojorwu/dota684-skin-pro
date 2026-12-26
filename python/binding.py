"""Обёртка над Rust-ядром dota_core (PyO3). Все функции возвращают dict/list."""
import importlib.util
import json
import os

_here = os.path.dirname(os.path.abspath(__file__))

_CANDIDATES = [
    os.path.join(_here, "dota_core.pyd"),
    os.path.join(_here, "..", "target", "release", "dota_core.dll"),
]

_mod = None
for _c in _CANDIDATES:
    if os.path.exists(_c):
        _spec = importlib.util.spec_from_file_location("dota_core", _c)
        _mod = importlib.util.module_from_spec(_spec)
        _spec.loader.exec_module(_mod)
        break

if _mod is None:
    raise RuntimeError(
        "dota_core не найден. Запусти build.bat (или cargo build --release) "
        "и скопируй target/release/dota_core.dll в python/dota_core.pyd"
    )


def _call(fn, *args):
    return json.loads(fn(*args))


def load_database(dota_dir: str) -> dict:
    return _call(_mod.load_database, dota_dir)


def get_heroes() -> list:
    return _call(_mod.get_heroes)


def get_hero_info(hero: str) -> dict:
    return _call(_mod.get_hero_info, hero)


def get_preview(hero: str, source_id: str = "", target_id: str = "") -> dict:
    return _call(_mod.get_preview, hero, source_id, target_id)


def apply_skin(hero: str, target_id: str, source_id: str) -> dict:
    return _call(_mod.apply_skin, hero, target_id, source_id)


def list_mods() -> list:
    return _call(_mod.list_mods)


def remove_mod(index: int) -> dict:
    return _call(_mod.remove_mod, index)


def reset_all() -> dict:
    return _call(_mod.reset_all)
