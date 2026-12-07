@echo off
rem Load MSVC BuildTools environment (VS Community install lacks msvcrt.lib), build, copy single exe to dist\
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
cargo build --release %*
if errorlevel 1 exit /b 1
if not exist dist mkdir dist
copy /y target\x86_64-pc-windows-msvc\release\post-tracker.exe dist\post-tracker.exe >nul
echo Build OK: dist\post-tracker.exe
