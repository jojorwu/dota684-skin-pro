# Статус проекта: Dota 6.84 SkinChanger + подмена инвентаря

Дата: 26.12 (сессия RE/инъекции). Проект: `D:\dota684-skin-pro-master`.

## Цель

1. **Скины** (готово): применять/снимать моды heroes/items через VDF-патчи,
   registry `installed_mods.json`, 3D-превью, UI.
2. **Подмена инвентаря через инъекцию** (в работе): один `spoof.dll` +
   `injector.exe`, конфиг `spoof_items.json`. Должно работать:
   - на **чужих серверах** (клиент получает список инвентаря по Steam GC);
   - против **ботов** (локальный listen-server в том же процессе → хуки и
     client.dll, и server.dll).

## Что сделано (эти сессии)

### Инфраструктура
- `injector/` (Rust, i686): CreateProcess → VirtualAllocEx → WriteProcessMemory
  → CreateRemoteThread(LoadLibraryW). Проверено: **DLL реально инжектируется
  в dota.exe** (`spoof.dll инжектирована`, pid 5808).
- `spoof/` (C++, MSVC i386): `spoof.dll` — лог `spoof.log`, конфиг
  `spoof_items.json`, **рабочий inline-хук** (5-byte detour + trampoline) на
  `addItem` инвентаря с дампом структуры в лог. Отложенная установка: DLL
  ждёт загрузки client.dll в фоновом потоке (проверено в живой игре:
  `hook client.dll+0x556cd0 (addItem) установлен`).
- `build.bat` собирает всё: pyd + preview.exe + injector.exe + spoof.dll.

### Реверс-инжиниринг (Frida + craft-anything/Ghidra)
- Frida 17.32.3: attach к 32-бит доте часто падает (`unable to allocate
  target memory` — 32-бит адресное пространство забито); **надёжный путь —
  spawn через Frida + attach сразу** (работает в меню).
- Живые базы (сессия): `client.dll @ 0x78230000`, `server.dll @ 0x500B0000`.
- Якоря (строки) найдены в обеих DLL: `CDOTA_UnitInventory::Think`,
  `DOTA_CM_FreeInventory`, `SendGCMsg`, `SteamGameCoordinator`,
  `item_whitelist.txt` (server), `target_steam_id` (client+server).
- Ghidra (craft-anything native-function-study):
  - `client.dll+0x10556cd0` (rva `0x556cd0`) — **виртуальная функция
    addItem инвентаря** (262 vtable-ссылок; использует строки `item_rapier`,
    `item_refresher`, `item_cheese`, `itemname`, `dota_inventory_item_added`).
    Хук подтверждён в живом матче: события `addItem` ловятся, аргумент —
    указатель на структуру инвентаря (внутри массив указателей на предметы,
    шаг 0x78 байт).
  - `client.dll+0x1078e270` — регистрация класса `CDOTA_UnitInventory`
    (имя +方法-указатели 0x10d85840/0x10d8584c/0x1144f7f8).
  - `server.dll+0x1092fbc0` — загрузка `item_whitelist.txt`
    (`m_pWhitelistKeyValues`, `whitelist_enable`, `mp_tournament_whitelist`).

## Что узнали (важное)

1. **Whitelist — не путь для ботов.** `item_whitelist.txt` в server.dll —
   это турнирный вайтлист (`mp_tournament_whitelist`); в обычном матче
   против ботов он не включён, и без файла «All items will be allowed».
   Значит, подмена для ботов — не через файл, а через то, откуда локальный
   сервер берёт список предметов игрока (`initial_inventory`,
   `CMsgRequestInventoryRefresh` в server.dll; строки без прямых ссылок —
   поиск по хэшу, нужен глубокий реверс).
2. **Строки-имена GC-сообщений не имеют прямых ссылок в коде** — Source
   хэширует имя сообщения в рантайме; искать хендлеры нужно по соседству
   с известными структурами/vtable, а не по строкам.
3. **32-битная дота почти не даёт памяти для Frida** после загрузки матча —
   хук/инъекцию ставить сразу после запуска (инжектор это умеет, Frida —
   только spawn-режим).
4. Хук `addItem` срабатывает в матче (19+ событий за минуту) — точка для
   подмены/инjekта предметов в клиенте подтверждена.

## Не доделано (следующие шаги)

1. **spoof.dll этап 3c**: понять формат структуры предмета (шаг 0x78, где
   item definition index / имя) и **инжектить** предметы из
   `spoof_items.json` (сейчас хук только дампит).
2. **Чужие серверы**: найти хендлер GC-сообщения инвентаря в client.dll
   (парсер `dota_gcmessages_client.proto`) и подменять список при получении;
   для этого нужен хук приёма GC (якоря `SendGCMsg`/`SteamGameCoordinator`
   найдены, хендлеры — нет).
3. **Боты**: хендлер `DOTA_CM_FreeInventory` в server.dll (по хэшу) —
   проверить, доверяет ли локальный сервер клиентскому списку; если да —
   подмена = правка структуры инвентаря в клиенте перед отправкой.
4. **UI**: кнопка «Запустить с подменой» в `python/app.py`
   (запуск `injector.exe --dota <dir> --dll spoof.dll`).
5. `spoof_items.json` пока пустой (0 байт) — нужен формат списка item_id.
6. Проверка всего пайплайна скинов e2e (apply/reset) после всех изменений.

## Файлы

- `spoof/src/dllmain.cpp` — хук + дамп (этап 3b, работает).
- `injector/src/main.rs` — инжектор (работает).
- `tools/re/recon.js`, `tools/re/hook_test.py`, `tools/re/spawn_re.py`,
  `tools/re/hook_dump.js`, `tools/re/dump_kv*.js` — RE-скрипты Frida
  (каталог `tools/re/` в .gitignore, временные файлы не в репозитории).
- `tools/re/recon_out.json`, `tools/re/xref_out.json` — результаты сканов.
- `docs/STATUS.md` — этот документ.