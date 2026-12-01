# Publishes a new version so every installed LenDo can update itself.
#
#   1. Raise `version` in Cargo.toml (for example 0.2.0 -> 0.3.0)
#   2. Commit your changes
#   3. Run:  .\release.ps1 "What changed in this version"
#
# This builds the installer, pushes, and creates a GitHub release tagged v<version>
# with dist\LenDo-<version>-setup.exe attached. The app checks that release on start.
param([string]$notes = "")
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$tag = "v$version"

if (git tag --list $tag) { throw "Tag $tag already exists. Raise the version in Cargo.toml first." }
if (git status --porcelain) { throw "You have uncommitted changes. Commit them first." }

& .\build-installer.ps1
$setup = "dist\LenDo-$version-setup.exe"

git push origin HEAD
if (-not $notes) { $notes = "LenDo $version" }
gh release create $tag $setup --title "LenDo $version" --notes $notes
Write-Host "Released $tag. Installed copies will offer the update next time they open."
