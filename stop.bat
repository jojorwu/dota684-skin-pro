@echo off
REM Безопасная остановка UI SkinChanger: убивает только процесс из .ui.pid,
REM чужие python-процессы (и агента) не трогает.
cd /d "%~dp0"
where python >nul 2>nul || (echo нет python в PATH & pause & exit /b 1)
python python\stop.py
exit /b %errorlevel%