@echo off
setlocal
cd /d "%~dp0"

set /p VERSION=<version.txt

echo [1/3] Building keymapper.exe ...
cargo build --release --manifest-path keymapper\Cargo.toml
if errorlevel 1 exit /b 1

echo [2/3] Cleaning dist ...
if exist dist rmdir /s /q dist
if errorlevel 1 (
    echo Failed to clean dist. Close any running keymapper.exe from dist and retry.
    exit /b 1
)
mkdir dist

echo [3/3] Building installer ...
rem Align source timestamps to Inno Setup's 2-second granularity so unchanged
rem files are not needlessly replaced (which would lock wkb\wkbsvc.exe).
powershell -NoProfile -Command "Get-Item 'keymapper\target\release\keymapper.exe','keymapper\vendor\wkb\*' | ForEach-Object { $t = $_.LastWriteTimeUtc; $_.LastWriteTimeUtc = $t.AddTicks(-($t.Ticks %% 20000000)) }"
"C:\Users\Administrator\InnoSetup6\ISCC.exe" keymapper.iss
if errorlevel 1 exit /b 1

echo.
echo Built: dist\keymapper-Setup-%VERSION%.exe
