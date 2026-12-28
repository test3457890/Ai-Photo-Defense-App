param([switch]$Apply)

$ErrorActionPreference = 'Stop'
$checkout = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$repository = 'test3457890/Ai-Photo-Defense-App'
$allowedOrigins = @(
    "https://github.com/$repository",
    "https://github.com/$repository.git",
    "git@github.com:$repository.git",
    "ssh://git@github.com/$repository.git"
)

function Invoke-UpdateGit {
    $result = & git -C $checkout @args
    if ($LASTEXITCODE -ne 0) { throw "Git $($args[0]) failed. Review the message above." }
    return $result
}

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'Install Git for Windows to update a source checkout.' }
$root = Invoke-UpdateGit 'rev-parse' '--show-toplevel'
if ((Get-Item -LiteralPath $root).FullName -ne $checkout) { throw 'Run this from the original project checkout.' }
$remote = Invoke-UpdateGit 'remote' 'get-url' 'origin'
if ($remote -notin $allowedOrigins) { throw "The checkout must use the official $repository origin." }

$current = Invoke-UpdateGit 'rev-parse' 'HEAD'
$advertised = Invoke-UpdateGit 'ls-remote' '--exit-code' 'origin' 'refs/heads/main'
$match = [regex]::Match([string]$advertised, '^([a-f0-9]{40})\s+refs/heads/main$')
if (-not $match.Success) { throw 'GitHub did not return a valid main revision.' }
$latest = $match.Groups[1].Value
if ($current -eq $latest) {
    Write-Host 'This checkout is up to date.'
    return
}
Write-Host "Local $($current.Substring(0,7)); GitHub main $($latest.Substring(0,7))."
if (-not $Apply) {
    Write-Host 'To apply a fast-forward update after closing the app, run this script with -Apply.'
    return
}

if ((Invoke-UpdateGit 'branch' '--show-current') -ne 'main') { throw 'Switch to main before applying an update.' }
if (Invoke-UpdateGit 'status' '--porcelain' '--untracked-files=all') { throw 'Save or commit local changes before applying an update.' }
Invoke-UpdateGit 'fetch' '--no-tags' 'origin' 'refs/heads/main' | Out-Host
if ((Invoke-UpdateGit 'rev-parse' 'FETCH_HEAD') -ne $latest) { throw 'GitHub main moved during the check. Run the updater again.' }
if ((Invoke-UpdateGit 'rev-parse' 'HEAD') -ne $current -or
    (Invoke-UpdateGit 'branch' '--show-current') -ne 'main' -or
    (Invoke-UpdateGit 'status' '--porcelain' '--untracked-files=all')) {
    throw 'The checkout changed during the update check. Review it before trying again.'
}

& git -C $checkout merge-base --is-ancestor $current $latest
if ($LASTEXITCODE -ne 0) { throw 'GitHub main is not a fast-forward from this checkout.' }
Write-Host 'Incoming changes:'
Invoke-UpdateGit '--no-pager' 'log' '--no-color' '--format=%h %s' '-8' "$current..$latest" | ForEach-Object {
    Write-Host ([regex]::Replace([string]$_, '[\x00-\x1f\u202a-\u202e\u2066-\u2069]', ' '))
}
Write-Host 'Close the application and back up configuration and local data before applying.'
if ((Read-Host 'Install exactly this revision? [y/N]') -notin @('y','yes')) {
    Write-Host 'Update declined. The checkout has not changed.'
    return
}
if ((Invoke-UpdateGit 'rev-parse' 'HEAD') -ne $current -or
    (Invoke-UpdateGit 'branch' '--show-current') -ne 'main' -or
    (Invoke-UpdateGit 'remote' 'get-url' 'origin') -notin $allowedOrigins -or
    (Invoke-UpdateGit 'status' '--porcelain' '--untracked-files=all')) {
    throw 'The checkout changed while awaiting approval. Check again.'
}
$confirmed = Invoke-UpdateGit 'ls-remote' '--exit-code' 'origin' 'refs/heads/main'
if ($confirmed -ne $advertised) { throw 'GitHub main moved while awaiting approval. Check again.' }
Invoke-UpdateGit 'merge' '--ff-only' '--no-overwrite-ignore' $latest | Out-Host
Write-Host "Source updated to $($latest.Substring(0,7))."
