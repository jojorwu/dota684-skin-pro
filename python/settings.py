"""Настройки SkinChanger: язык (ru/en) и тема (light/dark), хранятся в settings.json."""
import json
import os

SETTINGS_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "settings.json")

# Тёплый графит + латунь + киноварь. Три роли текста (TEXT/MUTED/DIM), FAINT — только для подсказок.
THEMES = {
    "dark": {
        "CANVAS": "#0f1114", "SURFACE": "#16181c", "RAISED": "#202329",
        "INTERACTIVE": "#2a2e36", "HOVER": "#1c1f24", "HAIRLINE": "#2b2e35",
        "TEXT": "#dedbd4", "STRONG": "#f4f1ea", "MUTED": "#a9a59c",
        "DIM": "#8a867d", "FAINT": "#77736b",
        "GOLD": "#e2b955", "GOLD_HOVER": "#caa23f", "RED": "#d76b56",
        "RED_SOFT": "#33201c", "GREEN": "#94b060", "ON_ACCENT": "#17181a",
    },
    "light": {
        "CANVAS": "#f4f2ed", "SURFACE": "#fcfbf8", "RAISED": "#eae7e0",
        "INTERACTIVE": "#e0dcd4", "HOVER": "#efede8", "HAIRLINE": "#d9d5cc",
        "TEXT": "#26241f", "STRONG": "#12110e", "MUTED": "#5c574e",
        "DIM": "#787168", "FAINT": "#8a8378",
        "GOLD": "#8a6718", "GOLD_HOVER": "#735414", "RED": "#b23a28",
        "RED_SOFT": "#f8e4df", "GREEN": "#4f7a25", "ON_ACCENT": "#ffffff",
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
        "pick_hero_preview": "Выбери героя —\nпоявится 3D-превью", "open_3d": "3D-окно",
        "settings": "Настройки", "language": "Язык", "theme": "Тема",
        "ok": "OK", "cancel": "Отмена", "restart_note": "Применится после перезапуска",
        "db_idle": "База не загружена", "db_loading": "Загрузка базы предметов",
        "db_loaded": "База предметов загружена",
        "heroes_count": "{n} героев", "files_vpk": "{n} файлов в pak01_dir.vpk",
        "empty": "пусто", "rendering": "Рендер…", "preview_failed": "Превью не загрузилось",
        "preview_missing": "Нет preview.exe — выполни build.bat",
        "no_hero_first": "Сначала выбери героя", "pick_mod": "Сначала выбери мод справа",
        "no_mods_to_reset": "Установленных модов нет",
        "pick_all": "Выбери героя, вещь и скин",
        "select_hero": "Выбери героя", "no_vpk": "Внутри нет pak01_dir.vpk.",
        "wrong_dir": "Не та папка", "need_dota_subdir": "Нужна подпапка dota рядом с файлами клиента.",
        "choose_dir_title": "Папка dota с pak01_dir.vpk",
        "hero_failed": "Герой не открылся", "apply_failed": "Скин не применён",
        "skin_applied": "Скин применён", "applied_fmt": "Применено: {title}",
        "apply_stats": "моделей: {models} · pcf: {pcf} · иконок: {icons} · звуков: {sounds}",
        "confirm_delete_title": "Удалить мод",
        "confirm_delete_body": "{meta} — остальные моды не тронем.",
        "delete_btn": "Удалить", "mod_not_deleted": "Мод не удалён",
        "mod_deleted_fmt": "Удалено файлов: {n}",
        "reset_confirm_body": "Удалить {count} {files} и вернуть оригиналы.",
        "reset_btn": "Сбросить", "reset_failed": "Сброс не выполнен",
        "files_cleared_fmt": "Очищено файлов: {n}",
        "got_it": "Понятно", "good": "Хорошо",
        "tag_base": "БАЗА", "tag_skin": "СКИН",
    },
    "en": {
        "hero": "Hero", "hero_search": "Search hero", "no_heroes": "No heroes",
        "select_hero_left": "Pick a hero on the left", "replace": "Replace",
        "skin": "Skin", "skin_search": "Search skin", "select_item_first": "Pick an item first",
        "installed_mods": "Installed mods", "no_mods": "No mods",
        "remove_selected": "Remove selected", "reset_all": "Reset all skins",
        "apply": "Apply skin", "enter_apply": "Enter — apply",
        "ready": "Ready", "client_dir": "Client folder", "preview": "3D preview",
        "pick_hero_preview": "Pick a hero —\n3D preview appears here", "open_3d": "3D window",
        "settings": "Settings", "language": "Language", "theme": "Theme",
        "ok": "OK", "cancel": "Cancel", "restart_note": "Applies after restart",
        "db_idle": "Item database not loaded", "db_loading": "Loading item database",
        "db_loaded": "Item database loaded",
        "heroes_count": "{n} heroes", "files_vpk": "{n} files in pak01_dir.vpk",
        "empty": "empty", "rendering": "Rendering…", "preview_failed": "Preview failed to load",
        "preview_missing": "preview.exe is missing — run build.bat",
        "no_hero_first": "Pick a hero first", "pick_mod": "Pick a mod on the right",
        "no_mods_to_reset": "No installed mods",
        "pick_all": "Pick a hero, item and skin",
        "select_hero": "Pick a hero", "no_vpk": "No pak01_dir.vpk inside.",
        "wrong_dir": "Wrong folder", "need_dota_subdir": "Need a 'dota' subfolder next to client files.",
        "choose_dir_title": "Dota folder with pak01_dir.vpk",
        "hero_failed": "Hero failed to open", "apply_failed": "Skin not applied",
        "skin_applied": "Skin applied", "applied_fmt": "Applied: {title}",
        "apply_stats": "models: {models} · pcf: {pcf} · icons: {icons} · sounds: {sounds}",
        "confirm_delete_title": "Delete mod",
        "confirm_delete_body": "{meta} — other mods stay untouched.",
        "delete_btn": "Delete", "mod_not_deleted": "Mod not deleted",
        "mod_deleted_fmt": "Files deleted: {n}",
        "reset_confirm_body": "Delete {count} {files} and restore originals.",
        "reset_btn": "Reset", "reset_failed": "Reset failed",
        "files_cleared_fmt": "Files cleared: {n}",
        "got_it": "Got it", "good": "OK",
        "tag_base": "BASE", "tag_skin": "SKIN",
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
