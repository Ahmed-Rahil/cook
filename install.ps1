# cook programming language installer (Windows PowerShell)
# Usage: irm https://ahmed-rahil.github.io/cook/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Version = if ($env:COOK_VERSION) { $env:COOK_VERSION } else { "1.0.1" }
$InstallDir = if ($env:COOK_INSTALL_DIR) { $env:COOK_INSTALL_DIR } else { Join-Path $HOME ".cook\bin" }
$Repo = if ($env:COOK_REPO) { $env:COOK_REPO } else { "Ahmed-Rahil/cook" }

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

# Only build from local source when invoked as a real script file inside a cook checkout,
# not when piped via `irm ... | iex` from an arbitrary directory.
$ScriptPath = $MyInvocation.MyCommand.Path
$ScriptDir = if ($ScriptPath -and (Test-Path $ScriptPath -PathType Leaf)) { Split-Path -Parent $ScriptPath } else { $null }
$LocalCargo = if ($ScriptDir) { Join-Path $ScriptDir "Cargo.toml" } else { $null }

if ($LocalCargo -and (Test-Path $LocalCargo) -and (Select-String -Path $LocalCargo -Pattern 'name = "cook"' -Quiet)) {
    Write-Host "[cook] building v$Version from local source..." -ForegroundColor Cyan
    Push-Location $ScriptDir
    try {
        cargo build --release
        Copy-Item (Join-Path $ScriptDir "target\release\cook.exe") (Join-Path $InstallDir "cook.exe") -Force
    } finally {
        Pop-Location
    }
} else {
    $OsArch = $null
    try {
        $OsArch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    } catch {
        $OsArch = $env:PROCESSOR_ARCHITECTURE
    }
    $IsArm64 = ($OsArch -eq "Arm64") -or ($OsArch -eq "ARM64") -or ($env:PROCESSOR_ARCHITECTURE -eq "ARM64")
    if ($IsArm64) {
        $Arch = "aarch64"
    } elseif ([Environment]::Is64BitOperatingSystem) {
        $Arch = "x86_64"
    } else {
        throw "unsupported architecture: $OsArch"
    }

    $BaseUrl = "https://github.com/$Repo/releases/download/v$Version"
    $Tmp = Join-Path $env:TEMP "cook-install-$PID"
    New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
    try {
        $Zip = "cook-v$Version-$Arch-pc-windows-msvc.zip"
        $Url = "$BaseUrl/$Zip"
        $ZipPath = Join-Path $Tmp $Zip
        try {
            Write-Host "[cook] downloading $Url..." -ForegroundColor Cyan
            Invoke-WebRequest -Uri $Url -OutFile $ZipPath -UseBasicParsing
        } catch {
            if ($Arch -eq "aarch64") {
                Write-Host "[cook] no Windows ARM64 asset found — falling back to x86_64-pc-windows-msvc (runs via emulation)" -ForegroundColor Yellow
                $Arch = "x86_64"
                $Zip = "cook-v$Version-$Arch-pc-windows-msvc.zip"
                $Url = "$BaseUrl/$Zip"
                $ZipPath = Join-Path $Tmp $Zip
                Write-Host "[cook] downloading $Url..." -ForegroundColor Cyan
                Invoke-WebRequest -Uri $Url -OutFile $ZipPath -UseBasicParsing
            } else {
                throw
            }
        }

        if ($env:COOK_SKIP_VERIFY -eq "1") {
            Write-Host "[cook] skipping SHA-256 verification (COOK_SKIP_VERIFY=1)" -ForegroundColor Yellow
        } else {
            $SumsUrl = "$BaseUrl/SHA256SUMS.txt"
            $SumsPath = Join-Path $Tmp "SHA256SUMS.txt"
            Write-Host "[cook] verifying SHA-256 checksum..." -ForegroundColor Cyan
            Invoke-WebRequest -Uri $SumsUrl -OutFile $SumsPath -UseBasicParsing
            $ExpectedHash = $null
            foreach ($line in Get-Content $SumsPath) {
                if ($line -match '^\s*([0-9a-fA-F]{64})\s+\*?(\S+)\s*$') {
                    if ($Matches[2] -eq $Zip) {
                        $ExpectedHash = $Matches[1].ToLowerInvariant()
                        break
                    }
                }
            }
            if (-not $ExpectedHash) {
                throw "no SHA-256 checksum entry found for $Zip in SHA256SUMS.txt (set COOK_SKIP_VERIFY=1 to bypass)"
            }
            $ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($ActualHash -ne $ExpectedHash) {
                throw "SHA-256 checksum mismatch for $Zip! expected $ExpectedHash, got $ActualHash"
            }
            Write-Host "[cook] verified SHA-256 checksum for $Zip" -ForegroundColor Green
        }

        Expand-Archive -Path $ZipPath -DestinationPath $Tmp -Force
        Copy-Item (Join-Path $Tmp "cook.exe") (Join-Path $InstallDir "cook.exe") -Force
    } finally {
        Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
    }
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$InstallDir;$UserPath", "User")
    Write-Host "[cook] added $InstallDir to your PATH (restart terminal to apply)" -ForegroundColor Yellow
}

Write-Host "[cook] ate and left no crumbs! installed to $InstallDir\cook.exe" -ForegroundColor Green
Write-Host "[cook] run: cook --version"
