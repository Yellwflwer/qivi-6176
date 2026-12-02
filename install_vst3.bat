@echo off
setlocal EnableExtensions

set "SCRIPT_DIR=%~dp0"
if "%SCRIPT_DIR:~-1%"=="\" set "SCRIPT_DIR=%SCRIPT_DIR:~0,-1%"

set "DO_BUILD=0"
if /I "%~1"=="--build" set "DO_BUILD=1"

set "SRC_ZIP=%SCRIPT_DIR%\QIVI 6176.vst3"
set "SRC_DEV=%SCRIPT_DIR%\target\bundled\QIVI 6176.vst3"

if "%DO_BUILD%"=="1" (
    echo [QIVI 6176] Building release VST3...
    pushd "%SCRIPT_DIR%"
    cargo xtask bundle qivi_6176 --release
    if errorlevel 1 (
        popd
        echo [ERROR] Build failed.
        pause
        exit /b 1
    )
    popd
)

if exist "%SRC_ZIP%" (
    set "SRC=%SRC_ZIP%"
) else if exist "%SRC_DEV%" (
    set "SRC=%SRC_DEV%"
) else (
    echo [ERROR] Khong tim thay "QIVI 6176.vst3".
    echo Chay lai voi: install_vst3.bat --build
    pause
    exit /b 1
)

net session >nul 2>&1
if errorlevel 1 (
    echo [QIVI 6176] Dang xin quyen Administrator...
    set "SELF=%~f0"
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath $env:SELF -Verb RunAs"
    exit /b 0
)

set "DST=C:\Program Files\Common Files\VST3\QIVI 6176.vst3"
echo [QIVI 6176] Source: %SRC%
echo [QIVI 6176] Target: %DST%

robocopy "%SRC%" "%DST%" /MIR /R:2 /W:1
if errorlevel 8 (
    echo.
    echo [ERROR] Copy that bai. Hay dong FL Studio / Studio One roi chay lai.
    pause
    exit /b 1
)

echo.
echo [OK] Da cai dat xong QIVI 6176.vst3 vao:
echo      %DST%
pause
exit /b 0
