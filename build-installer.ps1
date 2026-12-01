# Builds lendo.exe in release mode and wraps it in an NSIS installer.
# Output: dist\LenDo-<version>-setup.exe
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Building LenDo $version"

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$makensis = @(
    "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
    "$env:ProgramFiles\NSIS\makensis.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $makensis) { throw "NSIS not found. Install it from https://nsis.sourceforge.io" }

New-Item -ItemType Directory -Force dist | Out-Null
Push-Location installer
& $makensis /V2 "/DVERSION=$version" lendo.nsi
$code = $LASTEXITCODE
Pop-Location
if ($code -ne 0) { throw "makensis failed" }

Write-Host "Done: dist\LenDo-$version-setup.exe"
