# One-time setup for Mikraze's in-app updates (GitHub Releases).
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

Write-Host ""
Write-Host "=== Mikraze: set up in-app updates ===" -ForegroundColor DarkYellow
Write-Host ""
$repo = Read-Host "Your GitHub repository for Mikraze (like  yourname/mikraze  or paste its link)"
$repo = $repo.Trim() -replace '^https?://(www\.)?github\.com/', '' -replace '\.git$', '' -replace '/+$', ''
if ($repo -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') { throw "That doesn't look like 'yourname/reponame'." }

# 1. Signing key (stays on this PC; only its public half goes into the app).
$keyDir = Join-Path $env:USERPROFILE ".mikraze-keys"
$key = Join-Path $keyDir "updater.key"
New-Item -ItemType Directory -Force $keyDir | Out-Null
if (-not (Test-Path "node_modules")) { Write-Host "Installing build tools..."; npm install --no-audit --no-fund | Out-Null }
if (Test-Path $key) {
  Write-Host "Using your existing signing key: $key"
} else {
  Write-Host "Creating your signing key..."
  npx tauri signer generate --ci -w "$key" | Out-Null
  if (-not (Test-Path "$key.pub")) { throw "Key generation failed." }
}
$pub = (Get-Content "$key.pub" -Raw).Trim()

# 2. GitHub needs the private key (secret) to sign builds, and the public key (variable) to put in the app.
Write-Host ""
Write-Host "Step A: the PRIVATE key is copied. A GitHub page opens now:" -ForegroundColor DarkYellow
Write-Host "  Name: TAURI_SIGNING_PRIVATE_KEY   Secret: Ctrl+V   then 'Add secret'"
Get-Content $key -Raw | Set-Clipboard
Start-Process "https://github.com/$repo/settings/secrets/actions/new"
Read-Host "Press Enter when you've added the secret"

Write-Host ""
Write-Host "Step B: the PUBLIC key is copied. Another GitHub page opens now:" -ForegroundColor DarkYellow
Write-Host "  Name: MIKRAZE_UPDATER_PUBKEY   Value: Ctrl+V   then 'Add variable'"
$pub | Set-Clipboard
Start-Process "https://github.com/$repo/settings/variables/actions/new"
Read-Host "Press Enter when you've added the variable"
Set-Clipboard -Value " "

Write-Host ""
Write-Host "IMPORTANT: back up $key somewhere safe (USB stick / password manager)." -ForegroundColor Red
Write-Host "If you lose it, installed copies can't receive updates anymore. Never share it."
Write-Host ""
Read-Host "Press Enter to close"
