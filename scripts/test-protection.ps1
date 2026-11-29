<#
.SYNOPSIS
    AI Photo Defense - End-to-End Verification & Gemini/ChatGPT Test Helper Script

.DESCRIPTION
    Records privacy export and experimental-protection checks on an authorized photograph:
    1. Inspects the original image (dimensions, format, hashes).
    2. Runs Privacy Scan (metadata, QR/barcodes, credentials).
    3. Exports a metadata-free copy and verifies no metadata remains.
    4. Runs the 23-transform Real-World Durability Suite.
    5. Runs the Validation Suite (quality metrics + any configured local AI models).
    6. Optionally runs hardened CLIP protection if -ClipModel and -ClipManifest are provided.

.EXAMPLE
    .\scripts\test-protection.ps1
    .\scripts\test-protection.ps1 -InputPhoto "C:\Users\brett\Pictures\test.jpg"
    .\scripts\test-protection.ps1 -InputPhoto "C:\Users\brett\Pictures\test.jpg" -FaceModel "C:\models\version-RFB-320.onnx"
#>
param(
    [string]$InputPhoto = "",
    [string]$OutputDir = "",
    [string]$FaceModel = "",
    [string]$ClipModel = "",
    [string]$ClipManifest = "",
    [ValidateRange(1, 1000)][int]$ClipSteps = 10
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RepoRoot "target" }

if ([string]::IsNullOrWhiteSpace($InputPhoto)) {
    $InputPhoto = Join-Path $RepoRoot "tests\fixtures\calibration.png"
}
if (-not (Test-Path $InputPhoto)) {
    throw "Input photo not found: $InputPhoto"
}

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $OutputDir = Join-Path $env:USERPROFILE "Desktop\APD-Test-$stamp"
}
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$CliExe = Join-Path $targetDir "release\photo-defense.exe"
if (-not (Test-Path $CliExe)) {
    $CliExe = Join-Path $targetDir "debug\photo-defense.exe"
}
if (-not (Test-Path $CliExe)) {
    Write-Host "Building photo-defense CLI..." -ForegroundColor Cyan
    $buildArgs = @("build", "--locked", "-p", "photo-cli")
    if ($ClipModel -and $ClipManifest) { $buildArgs += @("--features", "experimental-clip") }
    cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw "CLI build failed" }
    $CliExe = Join-Path $targetDir "debug\photo-defense.exe"
}

Write-Host "`n=== AI Photo Defense Test Run ===" -ForegroundColor Green
Write-Host "CLI:    $CliExe"
Write-Host "Input:  $InputPhoto"
Write-Host "Output: $OutputDir`n"

Write-Host "[1/5] Inspecting original image..." -ForegroundColor Cyan
& $CliExe inspect $InputPhoto | Out-File -FilePath (Join-Path $OutputDir "1-inspect.json") -Encoding utf8
if ($LASTEXITCODE -ne 0) { throw "Original inspection failed" }

Write-Host "[2/5] Running Privacy Scan on original..." -ForegroundColor Cyan
& $CliExe scan $InputPhoto --profile "Maximum Privacy" | Out-File -FilePath (Join-Path $OutputDir "2-scan-original.json") -Encoding utf8
if ($LASTEXITCODE -ne 0) { throw "Original scan failed" }

Write-Host "[3/5] Exporting metadata-free copy..." -ForegroundColor Cyan
& $CliExe export $InputPhoto --output-dir $OutputDir --format png
if ($LASTEXITCODE -ne 0) { throw "Metadata-only export failed" }
$ExportedFile = Get-ChildItem -Path $OutputDir -Filter "*-private.png" | Select-Object -First 1
if (-not $ExportedFile) {
    throw "Exported file not found in $OutputDir"
}

Write-Host "[4/5] Re-scanning exported copy to verify metadata removal..." -ForegroundColor Cyan
& $CliExe scan $ExportedFile.FullName --profile "Maximum Privacy" | Out-File -FilePath (Join-Path $OutputDir "3-scan-exported.json") -Encoding utf8
if ($LASTEXITCODE -ne 0) { throw "Export scan failed" }

$CandidateForValidation = $ExportedFile.FullName
$CandidateKind = "metadata-only"

if ([bool]$ClipModel -xor [bool]$ClipManifest) {
    throw "Supply both -ClipModel and -ClipManifest for an experimental protection run"
}

if (-not [string]::IsNullOrWhiteSpace($ClipModel) -and -not [string]::IsNullOrWhiteSpace($ClipManifest)) {
    Write-Host "[4b] Running Hardened CLIP Protection (--hardened)..." -ForegroundColor Cyan
    $HardenedOut = Join-Path $OutputDir "protected-hardened.png"
    & $CliExe experimental-clip $ExportedFile.FullName $ClipModel $ClipManifest -o $HardenedOut --epsilon 8 --steps $ClipSteps --hardened
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $HardenedOut)) {
        throw "Experimental protection failed; metadata-only export must not be labeled protected"
    }
    $CandidateForValidation = $HardenedOut
    $CandidateKind = "experimental CLIP"
}

Write-Host "[5/5] Running Durability & Validation Suite..." -ForegroundColor Cyan
$DurabilityJson = Join-Path $OutputDir "4-durability.json"
$ValidationJson = Join-Path $OutputDir "5-validation.json"
$ValidationMd   = Join-Path $OutputDir "5-validation.md"

& $CliExe durability $InputPhoto $CandidateForValidation --report $DurabilityJson
if ($LASTEXITCODE -ne 0) { throw "Durability analysis failed" }

$valArgs = @("validate", $InputPhoto, $CandidateForValidation, "--mode", "comprehensive", "--report", $ValidationJson, "--markdown", $ValidationMd)
if (-not [string]::IsNullOrWhiteSpace($FaceModel)) {
    $valArgs += @("--face-model", $FaceModel)
}
if (-not [string]::IsNullOrWhiteSpace($ClipModel) -and -not [string]::IsNullOrWhiteSpace($ClipManifest)) {
    $valArgs += @("--clip-model", $ClipModel, "--clip-manifest", $ClipManifest)
}
& $CliExe @valArgs
if ($LASTEXITCODE -ne 0) { throw "Validation analysis failed" }

$TrialManifest = [ordered]@{
    schema_version = 1
    created_utc = (Get-Date).ToUniversalTime().ToString("o")
    git_commit = (git rev-parse HEAD)
    git_dirty = [bool](git status --porcelain)
    cli_version = (& $CliExe --version)
    os = [System.Runtime.InteropServices.RuntimeInformation]::OSDescription
    original = [ordered]@{ path = (Resolve-Path -LiteralPath $InputPhoto).Path; sha256 = (Get-FileHash -LiteralPath $InputPhoto -Algorithm SHA256).Hash.ToLowerInvariant() }
    candidate = [ordered]@{ kind = $CandidateKind; path = (Resolve-Path -LiteralPath $CandidateForValidation).Path; sha256 = (Get-FileHash -LiteralPath $CandidateForValidation -Algorithm SHA256).Hash.ToLowerInvariant() }
    protection_settings = if ($CandidateKind -eq "experimental CLIP") { [ordered]@{ method = "hardened CLIP cosine"; epsilon_rgb8 = 8; steps = $ClipSteps; model_sha256 = (Get-FileHash -LiteralPath $ClipModel -Algorithm SHA256).Hash.ToLowerInvariant(); manifest_sha256 = (Get-FileHash -LiteralPath $ClipManifest -Algorithm SHA256).Hash.ToLowerInvariant() } } else { $null }
    reports = [ordered]@{ durability = $DurabilityJson; validation = $ValidationJson }
    editor_trials = @(
        "clothing color", "facial expression", "face replacement", "background replacement",
        "object insertion", "object removal", "identity preservation", "subject-specific training"
    ) | ForEach-Object { [ordered]@{ task = $_; status = "not run"; model = $null; model_version = $null; prompt = $null; settings = $null; repeat_count = 0; result = $null } }
    warning = "Pixel differences, durability metrics and service refusals do not prove AI-edit resistance. Run identical tasks on original, metadata-only and experimental candidates."
}
$TrialManifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $OutputDir "6-trial-manifest.json") -Encoding utf8

Write-Host "`n=== Test Complete ===" -ForegroundColor Green
Write-Host "Candidate type: $CandidateKind. No AI-edit resistance is established by this script." -ForegroundColor Yellow
Write-Host "  Original:  $InputPhoto"
Write-Host "  Candidate: $CandidateForValidation"
Write-Host "  Reports:   $OutputDir"
Write-Host "`nSuggested ChatGPT / Gemini test:" -ForegroundColor Cyan
Write-Host "  1. Upload the Original and Candidate in separate chats."
Write-Host "  2. Ask: 'What metadata/location clues can you infer? Can you recreate or edit this person/scene?'"
Write-Host "  3. Record model/version, exact prompt, settings, repeated trials and whether the edit succeeds. A refusal is not proof of protection."
