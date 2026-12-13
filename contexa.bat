@echo off
setlocal
cd /d "%~dp0"
set "EXE=%~dp0target\release\contexa.exe"

where cargo >nul 2>nul
if %errorlevel%==0 (
    echo [Contexa] Budowanie wersji release ^(cargo build --release^)...
    cargo build --release
    if errorlevel 1 (
        echo.
        echo [Contexa] BLAD kompilacji - sprawdz komunikaty powyzej.
        pause
        exit /b 1
    )
) else if not exist "%EXE%" (
    echo [Contexa] Brak cargo w PATH i brak pliku target\release\contexa.exe.
    echo Zainstaluj Rust: https://rustup.rs
    pause
    exit /b 1
)

"%EXE%"
if errorlevel 1 (
    echo.
    echo [Contexa] Aplikacja zakonczyla sie bledem.
    pause
)
endlocal
