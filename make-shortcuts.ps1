# Tworzy skroty "Contexa" na Pulpicie i w menu Start systemu Windows.
# Uzycie:  powershell -ExecutionPolicy Bypass -File .\make-shortcuts.ps1
$ErrorActionPreference = 'Stop'

$projectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $projectDir 'target\release\contexa.exe'
if (-not (Test-Path $exe)) {
    throw "Brak pliku $exe - najpierw zbuduj aplikacje: cargo build --release"
}

$shell = New-Object -ComObject WScript.Shell
$targets = @(
    (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Contexa.lnk'),
    (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Contexa.lnk')
)

foreach ($linkPath in $targets) {
    $shortcut = $shell.CreateShortcut($linkPath)
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $projectDir
    $shortcut.IconLocation = "$exe,0"
    $shortcut.Description = 'Contexa - centrum dowodzenia narzedziami AI'
    $shortcut.Save()
    Write-Host "Utworzono skrot: $linkPath"
}
