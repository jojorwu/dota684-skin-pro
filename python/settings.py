"""Настройки SkinChanger: язык (ru/en) и тема (light/dark), хранятся в settings.json."""
import json
import os

SETTINGS_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "settings.json")

THEMES = {
    "dark": {
        "CANVAS": "#0c0c0c", "SURFACE": "#121315", "RAISED": "#1c2024",
        "INTERACTIVE": "#242c34", "HOVER": "#191b1e", "HAIRLINE": "#232529",
        "TEXT": "#d9d9d9", "STRONG": "#eeeeee", "MUTED": "#aaaaaa",
        "DIM": "#838282", "FAINT": "#535252",
        "GOLD": "#f8d300", "GOLD_HOVER": "#e0be00", "RED": "#c23c2a",
        "RED_SOFT": "#2a1613", "GREEN": "#92a525", "ON_ACCENT": "#111315",
    },
    "light": {
        "CANVAS": "#f2f3f5", "SURFACE": "#ffffff", "RAISED": "#e8eaed",
        "INTERACTIVE": "#dfe3e8", "HOVER": "#eef0f2", "HAIRLINE": "#d4d7db",
        "TEXT": "#202124", "STRONG": "#000000", "MUTED": "#5f6368",
        "DIM": "#80868b", "FAINT": "#9aa0a6",
        "GOLD": "#b8860b", "GOLD_HOVER": "#a0760a", "RED": "#c5221f",
        "RED_SOFT": "#fde8e8", "GREEN": "#4c7a1f", "ON_ACCENT": "#ffffff",
    },
}

# Переводы видимых подписей.
LANG = {
    "ru": {
        "hero": "Герой", "hero_search": "Поиск героя", "no_heroes": "Героев нет",
        "select_hero_left": "Выбери героя слева", "replace": "Заменяем",
        "skin": "Скин", "skin_search": "Поиск скина", "select_item_first": "Сначала выбери вещь",
        "installed_mods": "Установленные моды", "no_mods": "Модов нет",
        "remove_selected": "Удалить выбранный", "reset_all": "Сбросить все скины",
        "apply": "Применить скин", "enter_apply": "Enter — применить",
        "ready": "Готов", "client_dir": "Папка клиента", "preview": "3D-предпросмотр",
        "pick_hero_preview": "3D-предпросмотр\nвыбери героя", "open_3d": "3D-окно (вращение)",
        "settings": "Настройки", "language": "Язык", "theme": "Тема",
        "ok": "OK", "cancel": "Отмена", "restart_note": "Применится после перезапуска",
        "db_loading": "Загрузка базы предметов", "db_loaded": "База предметов загружена",
        "select_hero": "Выбери героя", "no_vpk": "Внутри нет pak01_dir.vpk.",
        "wrong_dir": "Не та папка", "need_dota_subdir": "Нужна подпапка dota рядом с файлами клиента.",
        "skin_applied": "Скин применён", "reset_ok": "Сброшено",
    },
    "en": {
        "hero": "Hero", "hero_search": "Search hero", "no_heroes": "No heroes",
        "select_hero_left": "Pick a hero on the left", "replace": "Replace",
        "skin": "Skin", "skin_search": "Search skin", "select_item_first": "Pick an item first",
        "installed_mods": "Installed mods", "no_mods": "No mods",
        "remove_selected": "Remove selected", "reset_all": "Reset all skins",
        "apply": "Apply skin", "enter_apply": "Enter — apply",
        "ready": "Ready", "client_dir": "Client folder", "preview": "3D preview",
        "pick_hero_preview": "3D preview\npick a hero", "open_3d": "3D window (rotate)",
        "settings": "Settings", "language": "Language", "theme": "Theme",
        "ok": "OK", "cancel": "Cancel", "restart_note": "Applies after restart",
        "db_loading": "Loading item database", "db_loaded": "Item database loaded",
        "select_hero": "Pick a hero", "no_vpk": "No pak01_dir.vpk inside.",
        "wrong_dir": "Wrong folder", "need_dota_subdir": "Need a 'dota' subfolder next to client files.",
        "skin_applied": "Skin applied", "reset_ok": "Reset done",
    },
}

DEFAULT = {"lang": "ru", "theme": "dark"}


def load():
    cfg = dict(DEFAULT)
    if os.path.exists(SETTINGS_FILE):
        try:
            with open(SETTINGS_FILE, "r", encoding="utf-8") as f:
                cfg.update(json.load(f))
        except Exception:
            pass
    if cfg["lang"] not in ("ru", "en"):
        cfg["lang"] = "ru"
    if cfg["theme"] not in THEMES:
        cfg["theme"] = "dark"
    return cfg


def save(cfg):
    with open(SETTINGS_FILE, "w", encoding="utf-8") as f:
        json.dump(cfg, f, ensure_ascii=False, indent=2)


def theme(name):
    return THEMES.get(name, THEMES["dark"])


def make_t(lang):
    table = LANG.get(lang, LANG["ru"])
    def t(key):
        return table.get(key, key)
    return t