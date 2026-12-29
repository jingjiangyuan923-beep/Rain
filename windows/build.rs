use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=packaging/Rio.ico");
    println!("cargo:rerun-if-changed=packaging/Rio.exe.manifest");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}

#[cfg(target_os = "windows")]
fn embed_windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/Rio.ico");
    // gpui_platform_windows already embeds PerMonitorV2 + SegmentHeap + CommonControls6 manifest.
    res.set("ProductName", "Rio");
    res.set("FileDescription", "Rio — Native Project Editor & Terminal");
    if let Err(err) = res.compile() {
        println!("cargo:warning=failed to embed Windows resources: {err}");
    }
}

#[cfg(not(target_os = "windows"))]
fn embed_windows_resources() {
    use std::fs;
    use std::process::Command;

    let (Ok(manifest_raw), Ok(out_raw)) = (env::var("CARGO_MANIFEST_DIR"), env::var("OUT_DIR"))
    else {
        return;
    };
    let manifest_dir = PathBuf::from(manifest_raw);
    let out_dir = PathBuf::from(out_raw);
    let ico = manifest_dir.join("packaging/Rio.ico");
    if !ico.is_file() {
        return;
    }

    let rc_path = out_dir.join("rio.rc");
    let res_path = out_dir.join("rio.res");
    let ico_esc = ico.to_string_lossy().replace('\\', "/");
    // gpui_platform_windows already embeds the RT_MANIFEST resource; we embed our icon group (ID 1).
    let rc_content = format!("1 ICON \"{ico_esc}\"\n");
    if let Err(err) = fs::write(&rc_path, rc_content) {
        println!("cargo:warning=failed to write rio.rc: {err}");
        return;
    }

    let llvm_rc = env::var("LLVM_RC").unwrap_or_else(|_| "llvm-rc".to_string());
    // Run inside out_dir with relative filenames so llvm-rc on POSIX does not mistake
    // leading `/` paths (like `/Users/...`) for `/U` option flags.
    let output = Command::new(&llvm_rc)
        .current_dir(&out_dir)
        .args(["-no-preprocess", "-FO", "rio.res", "--", "rio.rc"])
        .output();

    match output {
        Ok(out) if out.status.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bin=Rio={}", res_path.display());
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            println!(
                "cargo:warning=llvm-rc failed ({}): {}",
                out.status,
                stderr.trim()
            );
        }
        Err(err) => {
            println!("cargo:warning=llvm-rc unavailable ({err}); skipping icon embedding");
        }
    }
}
