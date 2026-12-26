# План работ — Dota 6.84 SkinChanger

## Этап 1 — баги apply/reset (диагностика + фиксы)
- [x] `python/debug_apply.py` — CLI-диагностика (apply/reset/remove проверены на реальной доте)
- [x] Диагностика: файловый пайплайн исправен (apply→5 файлов, reset→0, legacy-реестр мигрируется через sync).
      Вывод: «не применяется в игре» = требует перезапуска Dota (движок кэширует VPK-пути при старте);
      pyd пересобран из актуального src.
- [ ] Ревью логики: same_slot-детект в apply_inner, attachment_priority, registry_patch_order

## Этап 2 — рефакторинг (модули вместо монолитов)
- [x] `src/api.rs` → `src/apply.rs` + `src/mods.rs` + фасад `api.rs` (12 тестов зелёные, e2e ок)
- [x] `python/ui.py` → `python/widgets.py` + `python/app.py` + вход `ui.py` (smoke-тест ок)
- [x] `cargo test` + прогон UI после каждого шага

## Этап 3 — инжектор + подмена инвентаря (работает и на чужом сервере, и против ботов)
- [x] RE через Frida+Ghidra: якоря и базы (client.dll+0x556cd0 = addItem инвентаря, 262 vtable-ссылки); whitelist — турнирный, не для ботов
- [x] `spoof/` — рабочий inline-хук (5-byte detour) на addItem + дамп структуры; отложенная установка после загрузки client.dll; проверено в живой игре («hook установлен»)
- [x] `injector/` — Rust-лаунчер dota.exe + CreateRemoteThread(LoadLibraryW); DLL реально инжектируется (spoof.log)
- [ ] Этап 3c: формат структуры предмета (шаг 0x78) + инject предметов из spoof_items.json
- [ ] Хендлер GC-инвентаря в client.dll (чужие серверы) и DOTA_CM_FreeInventory в server.dll (боты)
- [ ] Кнопка «Запустить с подменой» в UI

## Документация
- [x] `docs/STATUS.md` — цель, сделано, узнали, не доделано

## Этап 4 — сборка и проверка
- [x] build.bat: +injector, +spoof
- [x] cargo test (12 passed), smoke UI, e2e apply/reset на реальной доте