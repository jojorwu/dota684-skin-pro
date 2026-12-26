@echo off
REM Сборка ядра под Python 3.14, 3D-превью, инжектора и spoof.dll
set PYO3_PYTHON=C:\Users\maksi\AppData\Local\Programs\Python\Python314\python.exe
cargo build --release || exit /b 1
copy /Y target\release\dota_core.dll python\dota_core.pyd || exit /b 1
cargo build --release --manifest-path preview\Cargo.toml || exit /b 1
copy /Y preview\target\release\preview.exe target\release\preview.exe || exit /b 1
cargo build --release --target i686-pc-windows-msvc --manifest-path injector\Cargo.toml || exit /b 1
copy /Y injector\target\i686-pc-windows-msvc\release\injector.exe target\release\injector.exe || exit /b 1
call spoof\build_spoof.bat || exit /b 1
copy /Y spoof\spoof.dll target\release\spoof.dll || exit /b 1
echo Готово: dota_core.pyd + preview.exe + injector.exe + spoof.dll. Запуск: python python\ui.py