# One-time setup for Mikraze's in-app updates (GitHub Releases).
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

Write-Host ""
Write-Host "=== Mikraze: set up updates + invite-only activation ===" -ForegroundColor DarkYellow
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

# 3. Activation key: makes Mikraze invite-only. Codes are signed with it on this PC.
$act = Join-Path $keyDir "activation.key"
$actPub = Join-Path $keyDir "activation.pub"
if (-not (Test-Path $act)) {
  Write-Host "Creating your activation key..."
  $pair = node -e "const c=require('crypto');const k=c.generateKeyPairSync('ed25519');console.log(k.privateKey.export({format:'der',type:'pkcs8'}).subarray(-32).toString('hex')+' '+k.publicKey.export({format:'der',type:'spki'}).subarray(-32).toString('hex'))"
  $seed, $publicHex = $pair.Trim().Split(' ')
  if ($seed.Length -ne 64 -or $publicHex.Length -ne 64) { throw "Couldn't create the activation key (is Node.js installed?)." }
  [IO.File]::WriteAllText($act, $seed)
  [IO.File]::WriteAllText($actPub, $publicHex)
} else {
  Write-Host "Using your existing activation key: $act"
}
Write-Host ""
Write-Host "Step C: the ACTIVATION public key is copied. One more GitHub page opens now:" -ForegroundColor DarkYellow
Write-Host "  Name: MIKRAZE_ACTIVATION_PUBKEY   Value: Ctrl+V   then 'Add variable'"
(Get-Content $actPub -Raw).Trim() | Set-Clipboard
Start-Process "https://github.com/$repo/settings/variables/actions/new"
Read-Host "Press Enter when you've added the variable"
Set-Clipboard -Value " "

Write-Host ""
Write-Host "IMPORTANT: back up the folder $keyDir somewhere safe (USB stick / password manager)." -ForegroundColor Red
Write-Host "updater.key: without it installed copies can't get updates."
Write-Host "activation.key: without it you can't make codes for testers. Never share either file."
Write-Host ""
Write-Host "Done! Tell Claude, or push a new version, to start the first build." -ForegroundColor Green
Write-Host ""
Read-Host "Press Enter to close"
