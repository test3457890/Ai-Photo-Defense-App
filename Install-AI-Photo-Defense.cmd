@echo off
setlocal
set "APD_SETUP_SCRIPT=%~f0"
set "APD_SETUP_ARGS=%*"
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -Command "$source = [IO.File]::ReadAllText($env:APD_SETUP_SCRIPT); & ([scriptblock]::Create(($source -split '(?m)^# AI Photo Defense setup\r?$', 2)[1]))"
set "SETUP_EXIT=%ERRORLEVEL%"
if not "%SETUP_EXIT%"=="0" echo %APD_SETUP_ARGS% | findstr /i /c:"--check-install" /c:"--no-launch" >nul || pause
exit /b %SETUP_EXIT%
# AI Photo Defense setup
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$argsList = @()
if ($env:APD_SETUP_ARGS) {
    $argsList = @($env:APD_SETUP_ARGS -split '\s+' | Where-Object { $_ } | ForEach-Object { $_.Trim().ToLowerInvariant() })
}
$checkOnly = ($argsList -contains '--check-install')
$forceUpdate = ($argsList -contains '--update')
$noLaunch = ($argsList -contains '--no-launch')
$unknownArgs = @($argsList | Where-Object { $_ -notin @('--check-install', '--update', '--no-launch') })

$zipUrl = 'https://github.com/test3457890/Ai-Photo-Defense-App/archive/refs/heads/main.zip'
if ($env:APD_SOURCE_ZIP_URL) { $zipUrl = $env:APD_SOURCE_ZIP_URL }

$system = Join-Path $env:SystemRoot 'System32'
$curl = Join-Path $system 'curl.exe'
$tar = Join-Path $system 'tar.exe'

$install = Join-Path $env:LOCALAPPDATA 'AIPhotoDefense'
if ($env:APD_INSTALL_ROOT) { $install = [IO.Path]::GetFullPath($env:APD_INSTALL_ROOT) }
$appDir = Join-Path $install 'app'
$ready = Join-Path $install 'installed.json'
$binExe = Join-Path $install 'bin\photo-desktop.exe'
$targetDir = Join-Path $install 't'

$requiredFiles = @(
    'Cargo.toml',
    'Cargo.lock',
    'rust-toolchain.toml',
    'crates\desktop\Cargo.toml',
    'crates\cli\Cargo.toml'
)

function Invoke-Checked($command, $arguments) {
    & $command @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$(Split-Path $command -Leaf) failed (exit code $LASTEXITCODE)."
    }
}

function Test-InstalledApp($rootDir) {
    foreach ($rel in $requiredFiles) {
        $full = Join-Path $rootDir $rel
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
            throw "Installed AI Photo Defense is missing required file: $rel"
        }
    }
}

function Build-DesktopBinary($rootDir) {
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        Write-Host 'Rust cargo not found on PATH. Install Rust from https://rustup.rs/ and rerun Install-AI-Photo-Defense.cmd --update.'
        return
    }
    [IO.Directory]::CreateDirectory($targetDir) | Out-Null
    $prevTarget = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR = $targetDir
        Write-Host 'Building AI Photo Defense desktop binary (release)...'
        Push-Location $rootDir
        try {
            & $cargo.Source build --locked --release -p photo-desktop
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build failed (exit code $LASTEXITCODE)."
            }
        } finally {
            Pop-Location
        }
        $built = Join-Path $targetDir 'release\photo-desktop.exe'
        if (Test-Path -LiteralPath $built -PathType Leaf) {
            [IO.Directory]::CreateDirectory((Split-Path -LiteralPath $binExe)) | Out-Null
            Copy-Item -LiteralPath $built -Destination $binExe -Force
            Write-Host "Desktop binary ready at $binExe"
        }
    } finally {
        $env:CARGO_TARGET_DIR = $prevTarget
    }
}

$lock = $null
$stage = $null
$status = 0

try {
    if ($unknownArgs.Count -gt 0) {
        throw "Unknown setup option(s): $($unknownArgs -join ', '). Supported: --check-install, --update, --no-launch"
    }
    if (-not (Test-Path -LiteralPath $curl -PathType Leaf)) {
        throw 'Windows built-in curl.exe was not found (Windows 10 1803+ or Windows 11 required).'
    }
    if (-not (Test-Path -LiteralPath $tar -PathType Leaf)) {
        throw 'Windows built-in tar.exe was not found (Windows 10 1803+ or Windows 11 required).'
    }

    [IO.Directory]::CreateDirectory($install) | Out-Null
    $lock = [IO.File]::Open((Join-Path $install 'setup.lock'), 'OpenOrCreate', 'ReadWrite', 'None')

    if ($checkOnly) {
        if (-not (Test-Path -LiteralPath $ready -PathType Leaf)) {
            throw "AI Photo Defense is not installed at: $install"
        }
        Test-InstalledApp $appDir
        Write-Host "OK: AI Photo Defense install verified at $appDir"
    } else {
        $needsInstall = $forceUpdate -or (-not (Test-Path -LiteralPath $ready -PathType Leaf)) -or (-not (Test-Path -LiteralPath $appDir -PathType Container))
        if ($needsInstall) {
            $stage = Join-Path $install ('setup-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
            [IO.Directory]::CreateDirectory($stage) | Out-Null
            $archive = Join-Path $stage 'apd-main.zip'
            $unpack = Join-Path $stage 'unpacked'
            [IO.Directory]::CreateDirectory($unpack) | Out-Null

            Write-Host 'Downloading AI Photo Defense from GitHub...'
            Invoke-Checked $curl @(
                '--fail', '--location', '--silent', '--show-error',
                '--retry', '2', '--connect-timeout', '20', '--max-time', '180',
                '--output', $archive, $zipUrl
            )

            $digest = [Security.Cryptography.SHA256]::Create()
            $stream = [IO.File]::OpenRead($archive)
            try {
                $zipSha256 = [BitConverter]::ToString($digest.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
            } finally {
                $stream.Dispose()
                $digest.Dispose()
            }

            Write-Host 'Extracting package...'
            Invoke-Checked $tar @('-xf', $archive, '-C', $unpack)

            $extractedDirs = @(Get-ChildItem -LiteralPath $unpack -Directory)
            if ($extractedDirs.Count -ne 1) {
                throw "Expected one root directory inside archive, found $($extractedDirs.Count)."
            }
            $stagedApp = $extractedDirs[0].FullName
            Test-InstalledApp $stagedApp

            # Preserve user models, exports, and local reports on update
            $preserveDirs = @('models', 'exports', 'reports')
            if (Test-Path -LiteralPath $appDir -PathType Container) {
                foreach ($sub in $preserveDirs) {
                    $existingSub = Join-Path $appDir $sub
                    if (Test-Path -LiteralPath $existingSub -PathType Container) {
                        Copy-Item -LiteralPath $existingSub -Destination (Join-Path $stagedApp $sub) -Recurse -Force
                    }
                }
                $backupDir = Join-Path $stage 'previous-app'
                [IO.Directory]::Move($appDir, $backupDir)
            }

            [IO.Directory]::Move($stagedApp, $appDir)
            Test-InstalledApp $appDir
            if (-not $env:APD_SKIP_BUILD) {
                Build-DesktopBinary $appDir
            }

            $meta = @{
                source_url   = $zipUrl
                zip_sha256   = $zipSha256
                installed_at = (Get-Date).ToUniversalTime().ToString('o')
                app_dir      = $appDir
                binary_path  = $binExe
            } | ConvertTo-Json -Depth 3
            [IO.File]::WriteAllText($ready, $meta)
            Write-Host "Installed AI Photo Defense to $appDir (ZIP SHA-256: $zipSha256)"
        } else {
            Test-InstalledApp $appDir
            Write-Host "AI Photo Defense is already installed at $appDir"
        }

        if (-not $env:APD_SKIP_SHORTCUT) {
            $iconPath = Join-Path $appDir 'assets\icons\app.ico'
            $programs = [Environment]::GetFolderPath('Programs')
            $desktop = [Environment]::GetFolderPath('Desktop')
            $shell = New-Object -ComObject WScript.Shell
            foreach ($dir in @($programs, $desktop)) {
                $shortcutPath = Join-Path $dir 'AI Photo Defense.lnk'
                $shortcut = $shell.CreateShortcut($shortcutPath)
                if (Test-Path -LiteralPath $binExe -PathType Leaf) {
                    $shortcut.TargetPath = $binExe
                    $shortcut.Arguments = ''
                } else {
                    $shortcut.TargetPath = (Join-Path $appDir 'launch-ai-photo-defense.bat')
                    $shortcut.Arguments = ''
                }
                $shortcut.WorkingDirectory = $appDir
                $shortcut.Description = 'AI Photo Defense (offline Rust privacy workstation)'
                if (Test-Path -LiteralPath $iconPath -PathType Leaf) {
                    $shortcut.IconLocation = "$iconPath,0"
                }
                $shortcut.Save()
            }
            Write-Host 'Shortcuts ready in Start Menu and Desktop.'
        }

        if (-not $noLaunch) {
            if (Test-Path -LiteralPath $binExe -PathType Leaf) {
                Write-Host 'Launching AI Photo Defense...'
                Start-Process -FilePath $binExe -WorkingDirectory $appDir
            } else {
                Write-Host 'Launching AI Photo Defense via launcher...'
                Start-Process -FilePath (Join-Path $appDir 'launch-ai-photo-defense.bat') -WorkingDirectory $appDir
            }
        }
    }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    [Console]::Error.WriteLine('Setup did not finish. Resolve the error above and run setup again.')
    $status = 1
} finally {
    if ($stage -and (Split-Path -LiteralPath $stage) -eq $install -and (Test-Path -LiteralPath $stage)) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($lock) { $lock.Dispose() }
}
exit $status
