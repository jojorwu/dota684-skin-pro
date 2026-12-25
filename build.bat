@echo off
REM Сборка ядра под Python 3.14, раскладка .pyd для Python и 3D-превью
set PYO3_PYTHON=C:\Users\maksi\AppData\Local\Programs\Python\Python314\python.exe
cargo build --release || exit /b 1
copy /Y target\release\dota_core.dll python\dota_core.pyd || exit /b 1
cargo build --release --manifest-path preview\Cargo.toml || exit /b 1
copy /Y preview\target\release\preview.exe target\release\preview.exe || exit /b 1
echo Готово: dota_core.pyd + preview.exe обновлены. Запуск: python python\ui.py