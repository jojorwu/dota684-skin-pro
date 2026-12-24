@echo off
REM Запуск приложения. Не убивает чужие python-процессы.
cd /d "%~dp0"
where python >nul 2>nul || (echo нет python в PATH & pause & exit /b 1)
start "" python python\ui.py
exit /b 0