<#
.SYNOPSIS
    One-time Windows 11 setup script to allow Rio remote builds & debugging from macOS via SSH.
    Run this in an Administrator PowerShell inside your Windows 11 VM or PC.
.PARAMETER PublicKey
    Optional SSH public key string from macOS (~/.ssh/id_ed25519.pub).
#>
param(
    [string]$PublicKey = ""
)

$ErrorActionPreference = "Stop"

Write-Host "==> 1. Enabling Windows 11 built-in OpenSSH Server..."
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0 | Out-Null
Set-Service -Name sshd -StartupType Automatic
Start-Service sshd

if (-not (Get-NetFirewallRule -Name "OpenSSH-Server-In-TCP" -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -Name "OpenSSH-Server-In-TCP" `
        -DisplayName "OpenSSH Server (sshd)" `
        -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 | Out-Null
}

if ($PublicKey -ne "") {
    Write-Host "==> 2. Installing SSH public key for administrator login..."
    $AuthFile = "C:\ProgramData\ssh\administrators_authorized_keys"
    New-Item -ItemType Directory -Force -Path (Split-Path $AuthFile) | Out-Null
    Add-Content -Path $AuthFile -Value $PublicKey
    icacls.exe $AuthFile /inheritance:r | Out-Null
    icacls.exe $AuthFile /grant "NT AUTHORITY\SYSTEM:(F)" | Out-Null
    icacls.exe $AuthFile /grant "BUILTIN\Administrators:(F)" | Out-Null
    Restart-Service sshd
}

Write-Host "==> 3. Checking build prerequisites (Rust, Git, MSVC)..."
foreach ($tool in @("rustc", "cargo", "git")) {
    if (Get-Command $tool -ErrorAction SilentlyContinue) {
        Write-Host "  [OK] $tool -> $((Get-Command $tool).Source)"
    } else {
        Write-Host "  [MISSING] $tool (install via: winget install Rustlang.Rustup / Git.Git)"
    }
}

Write-Host ""
Write-Host "==> Current IPv4 addresses (use one in macOS ~/.ssh/config as Host win11):"
Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -notlike "127.*" -and $_.IPAddress -notlike "169.254.*" } | Format-Table InterfaceAlias, IPAddress -AutoSize
