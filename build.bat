@echo off
setlocal
chcp 65001 >nul
title GhostFolderX - Build
cd /d "%~dp0"

where cargo >nul 2>&1
if errorlevel 1 (
    echo [ERREUR] Rust ^(cargo^) est introuvable. Installez-le depuis https://rustup.rs
    pause & exit /b 1
)

echo Compilation en mode release...
cargo build --release || (echo [ERREUR] compilation & pause & exit /b 1)

if not exist dist mkdir dist
copy /y target\release\ghostfolderx.exe dist\GhostFolderX.exe >nul
echo.
echo Termine : %~dp0dist\GhostFolderX.exe
explorer "%~dp0dist"
pause
