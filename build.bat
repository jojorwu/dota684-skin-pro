@echo off
REM Сборка ядра и раскладка .pyd для Python
cargo build --release || exit /b 1
copy /Y target\release\dota_core.dll python\dota_core.pyd || exit /b 1
echo Готово: python\dota_core.pyd обновлён. Запуск: python python\ui.py
