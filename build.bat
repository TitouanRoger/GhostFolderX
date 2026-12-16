@echo off
setlocal
cd /d "%~dp0"
title GhostFolderX - build
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin"

where cargo >nul 2>&1
if errorlevel 1 (
  echo [ERREUR] Rust ^(cargo^) introuvable. Installez-le depuis https://rustup.rs
  goto :fail
)

cargo build --release || goto :fail

if not exist dist mkdir dist
copy /y target\release\ghostfolderx.exe dist\GhostFolderX.exe >nul || goto :fail
echo.
echo ===== OK : dist\GhostFolderX.exe =====

set "APP_VERSION="
for /f "tokens=3 delims= " %%V in ('findstr /b /c:"version" Cargo.toml') do (
  if not defined APP_VERSION set "APP_VERSION=%%~V"
)

set "ISCC="
for %%V in (7 6) do (
  for %%D in ("%LOCALAPPDATA%\Programs" "%ProgramFiles%" "%ProgramFiles(x86)%") do (
    if not defined ISCC if exist "%%~D\Inno Setup %%V\ISCC.exe" set "ISCC=%%~D\Inno Setup %%V\ISCC.exe"
  )
)
if defined ISCC (
  "%ISCC%" /Qp installer\GhostFolderX.iss || goto :fail
  echo ===== OK : dist\GhostFolderX-Setup.exe =====
) else (
  echo Inno Setup non installe : installeur ignore ^(https://jrsoftware.org/isinfo.php^).
)
pause
exit /b 0

:fail
echo.
echo ===== ECHEC : lisez le message d'erreur ci-dessus =====
pause
exit /b 1
