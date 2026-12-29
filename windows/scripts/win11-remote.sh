#!/bin/zsh
# Helper to sync windows/ and prebuilt JS assets to a Windows 11 host configured
# via SSH alias (default `win11` in ~/.ssh/config, override with `RIO_WIN_HOST`),
# run cross-compiled unit tests (`remote-test`), run interactive Session 1 GUI
# smoke verification (`smoke`), or build natively on Windows.
set -eu
cd "${0:A:h}/../.."

export PATH="$HOME/.cargo/bin:$(brew --prefix llvm 2>/dev/null)/bin:$PATH"
export COPYFILE_DISABLE=1

HOST="${RIO_WIN_HOST:-win11}"
REMOTE_DIR="${RIO_WIN_DIR:-C:/dev/RainIDE}"
ACTION="${1:-help}"

case "$ACTION" in
  sync)
    ssh "$HOST" "New-Item -ItemType Directory -Force -Path '$REMOTE_DIR/windows','$REMOTE_DIR/Sources/Rain/Assets' | Out-Null"
    tar --exclude='windows/target' -cf - windows Sources/Rain/Assets | ssh "$HOST" "tar -xf - -C '$REMOTE_DIR'"
    echo "Synced windows/ and read-only Assets/ to $HOST:$REMOTE_DIR"
    ;;
  test)
    "$0" sync
    ssh "$HOST" "Set-Location '$REMOTE_DIR'; cargo test --manifest-path windows/Cargo.toml --no-default-features --lib"
    ;;
  remote-test)
    TARGET="${2:-aarch64-pc-windows-msvc}"
    echo "==> Cross-compiling Rio core unit tests for $TARGET..."
    TEST_EXE="$(
      cargo xwin test \
        --manifest-path windows/Cargo.toml \
        --no-default-features \
        --lib \
        --no-run \
        --target "$TARGET" \
        --message-format=json \
      | python3 -c '
import json, sys
exe = ""
for line in sys.stdin:
    line = line.strip()
    if not line.startswith("{"):
        continue
    obj = json.loads(line)
    if obj.get("reason") == "compiler-artifact" and obj.get("profile", {}).get("test") and obj.get("executable"):
        exe = obj["executable"]
if not exe:
    sys.exit(1)
print(exe)
'
    )"
    echo "==> Test binary: $TEST_EXE"

    RUN_ID="rio-test-$$-$RANDOM"
    STAGE_LOCAL="$(mktemp -d)"
    cleanup_local() { rm -rf "$STAGE_LOCAL"; }
    trap cleanup_local EXIT

    mkdir -p "$STAGE_LOCAL/assets/Markdown" "$STAGE_LOCAL/assets/Office"
    cp "$TEST_EXE" "$STAGE_LOCAL/rio-tests.exe"
    cp Sources/Rain/Assets/Markdown/* "$STAGE_LOCAL/assets/Markdown/"
    cp Sources/Rain/Assets/Office/* "$STAGE_LOCAL/assets/Office/"

    echo "==> Uploading & running unit tests on $HOST ($RUN_ID)..."
    ssh "$HOST" "\$d = Join-Path \$env:TEMP '$RUN_ID'; New-Item -ItemType Directory -Force -Path \$d | Out-Null"
    tar -cf - -C "$STAGE_LOCAL" . | ssh "$HOST" "\$d = Join-Path \$env:TEMP '$RUN_ID'; tar -xf - -C \$d"

    set +e
    ssh "$HOST" "\$d = Join-Path \$env:TEMP '$RUN_ID'; & (Join-Path \$d 'rio-tests.exe') --nocapture; \$code = \$LASTEXITCODE; Remove-Item -Recurse -Force \$d -ErrorAction SilentlyContinue; exit \$code"
    RC=$?
    set -e
    if [[ $RC -ne 0 ]]; then
      ssh "$HOST" "\$d = Join-Path \$env:TEMP '$RUN_ID'; Remove-Item -Recurse -Force \$d -ErrorAction SilentlyContinue; exit 0" >/dev/null 2>&1 || true
      exit $RC
    fi
    echo "==> Remote unit tests passed on $HOST."
    ;;
  smoke)
    ARCH="${2:-arm64}"
    ZIP_LOCAL="dist/Windows/Rio-Windows-$ARCH.zip"
    if [[ ! -f "$ZIP_LOCAL" ]]; then
      echo "ERROR: $ZIP_LOCAL not found. Run 'zsh windows/scripts/build-cross.sh $ARCH' first."
      exit 1
    fi

    RUN_ID="rio-smoke-$$-$RANDOM"
    STAGE_LOCAL="$(mktemp -d)"
    cleanup_smoke_local() { rm -rf "$STAGE_LOCAL"; }
    trap cleanup_smoke_local EXIT

    cp "$ZIP_LOCAL" "$STAGE_LOCAL/Rio.zip"
    cat > "$STAGE_LOCAL/run-smoke.ps1" <<'EOF'
param([string]$WorkDir)
$ErrorActionPreference = "Stop"
$LogFile = Join-Path $WorkDir "smoke-result.txt"
$ExitFile = Join-Path $WorkDir "smoke-exit.txt"

function Write-SmokeLog([string]$Msg) {
    Add-Content -Path $LogFile -Value $Msg -Encoding UTF8
}

try {
    $AppDir = Join-Path $WorkDir "app"
    $RioExe = Join-Path $AppDir "Rio.exe"
    $BusyBoxExe = Join-Path $AppDir "tools\busybox.exe"
    $CrashLog = Join-Path $env:LOCALAPPDATA "Rio\logs\crash.log"
    $BeforeLen = if (Test-Path $CrashLog) { (Get-Item $CrashLog).Length } else { 0 }

    $DesktopDir = [Environment]::GetFolderPath("Desktop")
    $DemoDir = Join-Path $DesktopDir "Rio-Demo"
    if (Test-Path $DemoDir) {
        $Proc = Start-Process -FilePath $RioExe -ArgumentList @($DemoDir) -WorkingDirectory $AppDir -PassThru
        Write-SmokeLog "Started Rio.exe (PID=$($Proc.Id)) with project '$DemoDir'"
    } else {
        $Proc = Start-Process -FilePath $RioExe -WorkingDirectory $AppDir -PassThru
        Write-SmokeLog "Started Rio.exe (PID=$($Proc.Id)) without project argument"
    }

    Start-Sleep -Milliseconds 4500
    $Proc.Refresh()
    if ($Proc.HasExited) {
        throw "Rio.exe exited prematurely with code $($Proc.ExitCode)"
    }
    $RssMb = [math]::Round($Proc.WorkingSet64 / 1MB, 1)
    $PrivMb = [math]::Round($Proc.PrivateMemorySize64 / 1MB, 1)
    Write-SmokeLog "Alive after 4.5s: WorkingSet=${RssMb} MB, Private=${PrivMb} MB"

    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class RioWin32Close {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    public static int PostCloseToProcess(uint targetPid) {
        int count = 0;
        EnumWindows((hWnd, lParam) => {
            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid == targetPid && IsWindowVisible(hWnd)) {
                PostMessage(hWnd, 0x0010, IntPtr.Zero, IntPtr.Zero);
                count++;
            }
            return true;
        }, IntPtr.Zero);
        return count;
    }
}
"@

    $Sw = [System.Diagnostics.Stopwatch]::StartNew()
    $Sent = $Proc.CloseMainWindow()
    if (-not $Sent) {
        $Posted = [RioWin32Close]::PostCloseToProcess([uint32]$Proc.Id)
        Write-SmokeLog "CloseMainWindow returned false; PostMessage(WM_CLOSE) sent to $Posted window(s)"
    }
    if (-not $Proc.WaitForExit(5000)) {
        Stop-Process -Id $Proc.Id -Force -ErrorAction SilentlyContinue
        throw "Rio.exe did not exit within 5000ms after WM_CLOSE"
    }
    $Sw.Stop()
    Write-SmokeLog "Clean exit after WM_CLOSE in $($Sw.ElapsedMilliseconds) ms (ExitCode=$($Proc.ExitCode))"

    Start-Sleep -Milliseconds 300
    $LingeringRio = @(Get-CimInstance Win32_Process -Filter "Name='Rio.exe'" | Where-Object { $_.ExecutablePath -eq $RioExe })
    $LingeringBb = @(Get-CimInstance Win32_Process -Filter "Name='busybox.exe'" | Where-Object { $_.ExecutablePath -eq $BusyBoxExe })
    if ($LingeringRio.Count -gt 0 -or $LingeringBb.Count -gt 0) {
        throw "Lingering processes detected: Rio=$($LingeringRio.Count), busybox=$($LingeringBb.Count)"
    }

    $AfterLen = if (Test-Path $CrashLog) { (Get-Item $CrashLog).Length } else { 0 }
    if ($AfterLen -gt $BeforeLen) {
        throw "crash.log grew from $BeforeLen to $AfterLen bytes"
    }
    Write-SmokeLog "PASS: 0 lingering processes, 0 new crash.log entries."
    Set-Content -Path $ExitFile -Value "0" -NoNewline -Encoding ASCII
} catch {
    Write-SmokeLog "FAIL: $($_.Exception.Message)"
    Set-Content -Path $ExitFile -Value "1" -NoNewline -Encoding ASCII
}
EOF

    echo "==> Uploading $ZIP_LOCAL & smoke harness to $HOST ($RUN_ID)..."
    ssh "$HOST" "\$d = Join-Path \$env:TEMP '$RUN_ID'; New-Item -ItemType Directory -Force -Path \$d | Out-Null"
    tar -cf - -C "$STAGE_LOCAL" . | ssh "$HOST" "\$d = Join-Path \$env:TEMP '$RUN_ID'; tar -xf - -C \$d; Expand-Archive -Path (Join-Path \$d 'Rio.zip') -DestinationPath (Join-Path \$d 'app') -Force"

    echo "==> Running Session 1 GUI smoke test via schtasks (/IT)..."
    ssh "$HOST" "
      \$d = Join-Path \$env:TEMP '$RUN_ID'
      \$script = Join-Path \$d 'run-smoke.ps1'
      \$exitFile = Join-Path \$d 'smoke-exit.txt'
      \$logFile = Join-Path \$d 'smoke-result.txt'
      \$taskName = 'RioSmoke'
      \$tr = \"powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \`\"\$script\`\" -WorkDir \`\"\$d\`\"\"
      schtasks /Create /F /TN \$taskName /TR \$tr /SC ONCE /ST 23:59 /IT | Out-Null
      if (\$LASTEXITCODE -ne 0) {
        Remove-Item -Recurse -Force \$d -ErrorAction SilentlyContinue
        Write-Error 'Failed to create interactive scheduled task RioSmoke'
        exit 1
      }
      schtasks /Run /TN \$taskName | Out-Null
      \$deadline = (Get-Date).AddSeconds(25)
      while (-not (Test-Path \$exitFile) -and (Get-Date) -lt \$deadline) {
        Start-Sleep -Milliseconds 400
      }
      schtasks /Delete /TN \$taskName /F 2>&1 | Out-Null
      if (Test-Path \$logFile) {
        Get-Content \$logFile
      }
      \$code = if (Test-Path \$exitFile) { [int](Get-Content \$exitFile -Raw).Trim() } else { 2 }
      Remove-Item -Recurse -Force \$d -ErrorAction SilentlyContinue
      exit \$code
    "
    echo "==> GUI smoke test passed on $HOST."
    ;;
  build)
    "$0" sync
    ARCH="${2:-aarch64-pc-windows-msvc}"
    ssh "$HOST" "Set-Location '$REMOTE_DIR'; cargo build --manifest-path windows/Cargo.toml --release --bin Rio --target $ARCH"
    ;;
  package)
    "$0" sync
    ARCH="${2:-arm64}"
    ssh "$HOST" "Set-Location '$REMOTE_DIR'; & windows/scripts/build-win.ps1 -Arch $ARCH"
    ;;
  fetch-shaders)
    mkdir -p windows/packaging/shaders
    ssh "$HOST" "\$d = Get-ChildItem -Path '$REMOTE_DIR/windows/target' -Recurse -Filter 'quad_vs.cso' | Select-Object -First 1 -ExpandProperty DirectoryName; if (-not \$d) { exit 1 }; tar -cf - -C \$d ." | tar -xf - -C windows/packaging/shaders
    ls -la windows/packaging/shaders
    ;;
  *)
    echo "Usage: $0 {sync|test|remote-test [target]|smoke [arm64|x64]|build [target]|package [arm64|x64]|fetch-shaders}"
    exit 1
    ;;
esac
