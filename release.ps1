param(
    [Parameter(Mandatory=$true)]
    [string]$Version,
    [string]$Message = "Release"
)

$ErrorActionPreference = "Stop"
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
$cleanVer = $Version -replace '^v', ''

if ($cleanVer -notmatch '^\d+\.\d+\.\d+$') {
    throw "Invalid version format: $Version (expected X.Y.Z or vX.Y.Z)"
}

Write-Host "Updating version to $cleanVer (UTF-8 without BOM)..." -ForegroundColor Cyan

# 1. package.json
$pkg = [System.IO.File]::ReadAllText("package.json", $utf8NoBom) -replace '"version":\s*"[^"]+"', "`"version`": `"$cleanVer`""
[System.IO.File]::WriteAllText("package.json", $pkg, $utf8NoBom)

# 2. src-tauri/tauri.conf.json
$tauriConf = [System.IO.File]::ReadAllText("src-tauri\tauri.conf.json", $utf8NoBom) -replace '"version":\s*"[^"]+"', "`"version`": `"$cleanVer`""
[System.IO.File]::WriteAllText("src-tauri\tauri.conf.json", $tauriConf, $utf8NoBom)

# 3. src-tauri/Cargo.toml
$cargo = [System.IO.File]::ReadAllText("src-tauri\Cargo.toml", $utf8NoBom) -replace '(?m)^version\s*=\s*"[^"]+"', "version = `"$cleanVer`""
[System.IO.File]::WriteAllText("src-tauri\Cargo.toml", $cargo, $utf8NoBom)

# 4. Update Cargo.lock
Write-Host "Running cargo check..." -ForegroundColor Cyan
Push-Location src-tauri
cargo check
Pop-Location

# 5. Commit, tag and push
Write-Host "Pushing v$cleanVer to GitHub..." -ForegroundColor Green
git add .
git commit -m "Release v$cleanVer`: $Message"
git tag "v$cleanVer"
git push origin main --tags

Write-Host "Done! GitHub Actions is building v$cleanVer." -ForegroundColor Green