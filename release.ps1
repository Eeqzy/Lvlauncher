# Bumps version, commits, tags and pushes to Eeqzy/Lvlauncher to trigger GitHub Actions release.
param(
  [Parameter(Mandatory = $false)]
  [string]$Bump = "patch" # major | minor | patch | or explicit X.Y.Z
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

function Get-SemVerParts([string]$Version) {
  if ($Version -notmatch '^(\\d+)\\.(\\d+)\\.(\\d+)$') {
    throw "Некорректная версия: $Version"
  }
  return [int]$Matches[1], [int]$Matches[2], [int]$Matches[3]
}

$packagePath = Join-Path $PSScriptRoot "package.json"
$tauriConfPath = Join-Path $PSScriptRoot "src-tauri\tauri.conf.json"
$cargoTomlPath = Join-Path $PSScriptRoot "src-tauri\Cargo.toml"

$package = Get-Content $packagePath -Raw | ConvertFrom-Json
$current = [string]$package.version
$major, $minor, $patch = Get-SemVerParts $current

if ($Bump -match '^\d+\.\d+\.\d+$') {
  $next = $Bump
} elseif ($Bump -eq "major") {
  $next = "{0}.0.0" -f ($major + 1)
} elseif ($Bump -eq "minor") {
  $next = "{0}.{1}.0" -f $major, ($minor + 1)
} elseif ($Bump -eq "patch") {
  $next = "{0}.{1}.{2}" -f $major, $minor, ($patch + 1)
} else {
  throw "Используйте -Bump major|minor|patch|X.Y.Z"
}

Write-Host "Версия: $current -> $next"

$package.version = $next
$package | ConvertTo-Json -Depth 20 | Out-File -FilePath $packagePath -Encoding utf8

$tauri = Get-Content $tauriConfPath -Raw | ConvertFrom-Json
$tauri.version = $next
$tauri | ConvertTo-Json -Depth 30 | Out-File -FilePath $tauriConfPath -Encoding utf8

$cargo = Get-Content $cargoTomlPath -Raw
$cargo = [regex]::Replace($cargo, '(?m)^version\s*=\s*"[^"]+"', "version = `"$next`"", 1)
# Use UTF-8 without BOM for all files
[System.IO.File]::WriteAllText((Resolve-Path $packagePath), ($package | ConvertTo-Json -Depth 20), (New-Object System.Text.UTF8Encoding $false))
[System.IO.File]::WriteAllText((Resolve-Path $tauriConfPath), ($tauri | ConvertTo-Json -Depth 30), (New-Object System.Text.UTF8Encoding $false))
[System.IO.File]::WriteAllText((Resolve-Path $cargoTomlPath), $cargo, (New-Object System.Text.UTF8Encoding $false))

git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml
git commit -m "chore: release v$next"
git tag "v$next"

$remote = git remote get-url origin 2>$null
if (-not $remote) {
  git remote add origin "https://github.com/Eeqzy/Lvlauncher.git"
} elseif ($remote -notmatch "Eeqzy/Lvlauncher") {
  Write-Warning "Текущий origin: $remote (ожидался Eeqzy/Lvlauncher)"
}

git push -u origin HEAD
git push origin "v$next"

Write-Host ""
Write-Host "Готово. Тег v$next отправлен — GitHub Actions соберёт релиз."
Write-Host "Проверьте: https://github.com/Eeqzy/Lvlauncher/actions"