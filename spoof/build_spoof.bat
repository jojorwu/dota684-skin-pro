@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars32.bat" >nul
cd /d "%~dp0"
cl /nologo /LD /O2 src\dllmain.cpp /link /OUT:spoof.dll kernel32.lib || exit /b 1
if exist spoof.lib del spoof.lib
if exist dllmain.obj del dllmain.obj
echo OK: spoof.dll
