# Dota 6.84 SkinChanger Pro

Полноценный скин-ченджер для Dota Classic 6.84 (DotaLegacy). Архитектура: **Rust-ядро** (`dota_core`) выполняет всю тяжёлую работу (чтение VPK, парсинг VDF, патчи PCF/звуков/items_game, реестр модов), **Python (tkinter)** — интерфейс.

## Структура

```
D:/skin/
  Cargo.toml            — Rust-crate dota_core (cdylib + PyO3)
  src/
    lib.rs              — экспорт функций в Python
    api.rs              — load_database / apply_skin / remove_mod / reset_all
    vpk.rs              — чтение pak01_dir.vpk
    vdf.rs              — парсер KeyValues/VDF
    database.rs         — база героев/предметов, алиасы, visuals
    patch/pcf.rs        — бинарный патч строковой таблицы PCF
    patch/soundscript.rs— патч game_sounds_*.txt
    patch/items_game.rs — перенос visuals/particle_file
    registry.rs         — installed_mods.json, sync, cleanup, reset
  python/
    binding.py          — обёртка над dota_core (.pyd)
    ui.py               — tkinter UI
    dota_core.pyd       — собранное ядро (создаётся build.bat)
  tests/test_synth.py   — сквозной тест на синтетическом VPK
  build.bat             — сборка ядра + раскладка .pyd
```

## Сборка (разработчику)

Нужны: **Rust** (rustup) и **Python 3.10+**.

```
build.bat               — cargo build --release + копирование .pyd
python python/ui.py     — запуск приложения
python tests/test_synth.py — тест без реальной Dota
```

## Для пользователя

Готовый `python/ui.py` + `python/dota_core.pyd` + Python — всё работает без Rust.
Для одного exe: `pyinstaller --onefile python/ui.py` (ядро подхватится из каталога).

## API ядра

| Функция | Назначение |
|---|---|
| `load_database(dota_dir)` | открыть pak01_dir.vpk, построить базу, синхронизировать реестр |
| `get_heroes()` | список героев |
| `get_hero_info(hero)` | цели (БАЗА/СКИН) и косметика героя |
| `apply_skin(hero, target_id, source_id)` | применить скин: модели, PCF, items_game, иконки, звуки |
| `list_mods()` | установленные моды |
| `remove_mod(index)` | удалить мод по индексу |
| `reset_all()` | полный сброс |
