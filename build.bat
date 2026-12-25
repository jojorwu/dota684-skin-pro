@echo off
REM Сборка ядра, раскладка .pyd для Python и 3D-превью
cargo build --release || exit /b 1
copy /Y target\release\dota_core.dll python\dota_core.pyd || exit /b 1
cargo build --release --manifest-path preview\Cargo.toml || exit /b 1
copy /Y preview\target\release\preview.exe target\release\preview.exe || exit /b 1
echo Готово: dota_core.pyd + preview.exe обновлены. Запуск: python python\ui.py