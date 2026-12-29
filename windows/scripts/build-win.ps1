param(
    [ValidateSet("arm64", "x64")]
    [string]$Arch = "arm64"
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$Target = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }

Write-Host "==> Building Rio ($Arch / $Target)..."
cargo build --manifest-path (Join-Path $RepoRoot "windows\Cargo.toml") --release --bin Rio --target $Target
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$ExePath = Join-Path $RepoRoot "windows\target\$Target\release\Rio.exe"
$OutRoot = Join-Path $RepoRoot "dist\Windows"
$StageDir = Join-Path $OutRoot "Rio-$Arch"
$ZipPath = Join-Path $OutRoot "Rio-Windows-$Arch.zip"

if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "assets\Markdown") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "assets\Office") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "tools") | Out-Null

Copy-Item $ExePath (Join-Path $StageDir "Rio.exe")
Copy-Item (Join-Path $RepoRoot "Sources\Rain\Assets\Markdown\*") (Join-Path $StageDir "assets\Markdown\") -Force
Copy-Item (Join-Path $RepoRoot "Sources\Rain\Assets\Office\*") (Join-Path $StageDir "assets\Office\") -Force
$BusyBoxSrc = Join-Path $RepoRoot "windows\packaging\tools\busybox-$Arch.exe"
if (Test-Path $BusyBoxSrc) {
    Copy-Item $BusyBoxSrc (Join-Path $StageDir "tools\busybox.exe") -Force
    Copy-Item (Join-Path $RepoRoot "windows\packaging\tools\LICENSE-busybox.txt") (Join-Path $StageDir "tools\LICENSE-busybox.txt") -Force
}
Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $StageDir "LICENSE.txt") -Force
Copy-Item (Join-Path $RepoRoot "windows\packaging\THIRD-PARTY-LICENSES.md") (Join-Path $StageDir "THIRD-PARTY-LICENSES.md") -Force
Copy-Item (Join-Path $RepoRoot "windows\packaging\THIRD-PARTY-RUST-LICENSES.txt") (Join-Path $StageDir "THIRD-PARTY-RUST-LICENSES.txt") -Force

if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal

$Hash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash
Write-Host "==> Packaged: $ZipPath"
Write-Host "    SHA-256:  $Hash"
