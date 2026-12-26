# cook programming language installer (Windows PowerShell)
# Usage: irm https://ahmed-rahil.github.io/cook/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Version = if ($env:COOK_VERSION) { $env:COOK_VERSION } else { "1.0.0" }
$InstallDir = if ($env:COOK_INSTALL_DIR) { $env:COOK_INSTALL_DIR } else { Join-Path $HOME ".cook\bin" }
$Repo = if ($env:COOK_REPO) { $env:COOK_REPO } else { "Ahmed-Rahil/cook" }

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

$LocalCargo = Join-Path (Get-Location) "Cargo.toml"
if ((Test-Path $LocalCargo) -and (Select-String -Path $LocalCargo -Pattern 'name = "cook"' -Quiet)) {
    Write-Host "[cook] building from local source..." -ForegroundColor Cyan
    cargo build --release
    Copy-Item ".\target\release\cook.exe" (Join-Path $InstallDir "cook.exe") -Force
} else {
    $Arch = if ([Environment]::Is64BitOperatingSystem) { "x86_64" } else { throw "unsupported architecture" }
    $Zip = "cook-v$Version-$Arch-pc-windows-msvc.zip"
    $Url = "https://github.com/$Repo/releases/download/v$Version/$Zip"
    $Tmp = Join-Path $env:TEMP "cook-install-$PID"
    New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
    try {
        Write-Host "[cook] downloading $Url..." -ForegroundColor Cyan
        Invoke-WebRequest -Uri $Url -OutFile (Join-Path $Tmp $Zip)
        Expand-Archive -Path (Join-Path $Tmp $Zip) -DestinationPath $Tmp -Force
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
