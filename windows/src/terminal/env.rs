//! Shell discovery (Win11: Built-in Linux Shell `tools/busybox.exe` -> Git Bash -> PowerShell -> CMD,
//! plus optional WSL & explicit user default selection), terminal environment sanitization,
//! and link-click protection. Mirrors `Sources/AppCore/Terminal/TerminalHostWindow.swift`.

use crate::core::path_util::ShellKind;
#[cfg(windows)]
use crate::core::prefs::Preferences;
use std::collections::HashMap;
#[cfg(not(windows))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::OnceLock;

pub const TERMINAL_SCROLLBACK_LINES: usize = 10_000;

const STRIPPED_ENV_KEYS: &[&str] = &[
    "TERM_PROGRAM_VERSION",
    "TMUX",
    "TMUX_PANE",
    "ZELLIJ",
    "ITERM_SESSION_ID",
    "KITTY_WINDOW_ID",
    "WEZTERM_PANE",
    "GHOSTTY_RESOURCES_DIR",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellChoice {
    #[default]
    Auto,
    BuiltinSh,
    GitBash,
    Wsl,
    PowerShell,
    Cmd,
}

impl ShellChoice {
    pub fn from_pref(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sh" | "linux" | "busybox" => Self::BuiltinSh,
            "git-bash" | "bash" => Self::GitBash,
            "wsl" => Self::Wsl,
            "powershell" | "pwsh" => Self::PowerShell,
            "cmd" => Self::Cmd,
            _ => Self::Auto,
        }
    }

    pub fn as_pref(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::BuiltinSh => "sh",
            Self::GitBash => "git-bash",
            Self::Wsl => "wsl",
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Auto | Self::BuiltinSh => "内置 Linux Shell (sh)",
            Self::GitBash => "Git Bash",
            Self::Wsl => "WSL (Linux)",
            Self::PowerShell => "PowerShell",
            Self::Cmd => "命令提示符 (CMD)",
        }
    }

    /// Resolve `Auto` to the concrete shell that will be launched on this machine.
    pub fn effective(self) -> Self {
        if self != Self::Auto {
            return self;
        }
        #[cfg(windows)]
        {
            if find_builtin_busybox().is_some() {
                Self::BuiltinSh
            } else if find_git_bash().is_some() {
                Self::GitBash
            } else {
                Self::PowerShell
            }
        }
        #[cfg(not(windows))]
        {
            Self::BuiltinSh
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellLaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub kind: ShellKind,
    pub display_name: String,
    pub extra_env: HashMap<String, String>,
}

impl ShellLaunchSpec {
    /// Discover the preferred interactive shell on Windows 11 (zero-dependency built-in Linux `sh`
    /// first when bundled, then Git Bash -> PowerShell -> CMD) or `/bin/zsh` on macOS dev.
    pub fn discover_default() -> Self {
        Self::discover_for(ShellChoice::Auto)
    }

    pub fn discover_for(choice: ShellChoice) -> Self {
        #[cfg(windows)]
        {
            match choice {
                ShellChoice::Auto => {
                    if let Some(bb) = build_builtin_sh_spec() {
                        return bb;
                    }
                    if let Some(gb) = build_git_bash_spec() {
                        return gb;
                    }
                    build_powershell_spec()
                }
                ShellChoice::BuiltinSh => build_builtin_sh_spec()
                    .or_else(build_git_bash_spec)
                    .unwrap_or_else(build_powershell_spec),
                ShellChoice::GitBash => build_git_bash_spec()
                    .or_else(build_builtin_sh_spec)
                    .unwrap_or_else(build_powershell_spec),
                ShellChoice::Wsl => {
                    if let Some(wsl) = find_on_path("wsl.exe") {
                        Self {
                            program: wsl,
                            args: Vec::new(),
                            kind: ShellKind::Posix,
                            display_name: "wsl".into(),
                            extra_env: HashMap::new(),
                        }
                    } else {
                        Self::discover_for(ShellChoice::Auto)
                    }
                }
                ShellChoice::PowerShell => build_powershell_spec(),
                ShellChoice::Cmd => Self {
                    program: PathBuf::from(r"C:\Windows\System32\cmd.exe"),
                    args: Vec::new(),
                    kind: ShellKind::Cmd,
                    display_name: "cmd".into(),
                    extra_env: HashMap::new(),
                },
            }
        }
        #[cfg(not(windows))]
        {
            let _ = choice;
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            let display_name = Path::new(&shell)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("zsh")
                .to_string();
            Self {
                program: PathBuf::from(shell),
                args: vec!["-l".into()],
                kind: ShellKind::Posix,
                display_name,
                extra_env: HashMap::new(),
            }
        }
    }

    pub fn for_kind(kind: ShellKind) -> Self {
        match kind {
            ShellKind::PowerShell => Self::discover_for(ShellChoice::PowerShell),
            ShellKind::Cmd => Self::discover_for(ShellChoice::Cmd),
            ShellKind::Posix => Self::discover_for(ShellChoice::BuiltinSh),
        }
    }

    pub fn has_builtin_sh() -> bool {
        #[cfg(windows)]
        {
            find_builtin_busybox().is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn has_git_bash() -> bool {
        #[cfg(windows)]
        {
            find_git_bash().is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn has_wsl() -> bool {
        #[cfg(windows)]
        {
            static HAS_WSL: OnceLock<bool> = OnceLock::new();
            *HAS_WSL.get_or_init(|| find_on_path("wsl.exe").is_some())
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

#[cfg(windows)]
const BUILTIN_SH_PROFILE: &str = r#"# Rio built-in hybrid Linux + Windows shell profile (BusyBox-w32)
# Switch Win32 console codepage to UTF-8 so Windows tools (ipconfig, dir, tasklist, winget) render Chinese cleanly.
chcp.com 65001 >/dev/null 2>&1

# Linux defaults & colorized aliases
alias ls='ls --color=auto'
alias ll='ls -la --color=auto'
alias la='ls -A --color=auto'
alias l='ls -CF --color=auto'
alias grep='grep --color=auto'
alias cls='clear'
export PAGER='less -R'

# Preserve Windows cmd.exe internal commands alongside Linux commands (zero collision)
dir()   { cmd.exe /c dir "$@"; }
copy()  { cmd.exe /c copy "$@"; }
del()   { cmd.exe /c del "$@"; }
ren()   { cmd.exe /c ren "$@"; }
md()    { cmd.exe /c md "$@"; }
rd()    { cmd.exe /c rd "$@"; }
ver()   { cmd.exe /c ver "$@"; }
start() { cmd.exe /c start "" "$@"; }
open()  { cmd.exe /c start "" "$@"; }
win()   { cmd.exe /c "$@"; }
pw()    { powershell.exe -NoLogo -NoProfile -Command "$@"; }

PS1='\[\033]9;9;$PWD\007\]\[\033[38;2;145;182;240m\]\W\[\033[0m\] \[\033[38;2;133;142;156m\]$\[\033[0m\] '
[ -f "$HOME/.rio_shrc" ] && . "$HOME/.rio_shrc"
"#;

#[cfg(windows)]
fn ensure_builtin_shell_profile() -> Option<(PathBuf, PathBuf)> {
    static PROFILE_PATHS: OnceLock<Option<(PathBuf, PathBuf)>> = OnceLock::new();
    PROFILE_PATHS
        .get_or_init(|| {
            let dir = Preferences::shell_dir()?;
            let _ = std::fs::create_dir_all(&dir);
            let profile = dir.join("rio_profile.sh");
            let history = dir.join("sh_history");
            let need_write = std::fs::read_to_string(&profile)
                .map(|s| s != BUILTIN_SH_PROFILE)
                .unwrap_or(true);
            if need_write {
                let _ = std::fs::write(&profile, BUILTIN_SH_PROFILE);
            }
            Some((profile, history))
        })
        .clone()
}

#[cfg(windows)]
fn find_builtin_busybox() -> Option<PathBuf> {
    static BUSYBOX: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUSYBOX
        .get_or_init(|| {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let bundled = dir.join("tools").join("busybox.exe");
                    if bundled.is_file() {
                        return Some(bundled);
                    }
                    let sibling = dir.join("busybox.exe");
                    if sibling.is_file() {
                        return Some(sibling);
                    }
                }
            }
            None
        })
        .clone()
}

#[cfg(windows)]
fn find_git_bash() -> Option<PathBuf> {
    static GIT_BASH: OnceLock<Option<PathBuf>> = OnceLock::new();
    GIT_BASH
        .get_or_init(|| {
            let mut candidates = vec![
                PathBuf::from(r"C:\Program Files\Git\bin\bash.exe"),
                PathBuf::from(r"C:\Program Files\Git\usr\bin\bash.exe"),
                PathBuf::from(r"C:\Program Files (x86)\Git\bin\bash.exe"),
            ];
            if let Some(local) = dirs::data_local_dir() {
                candidates.push(
                    local
                        .join("Programs")
                        .join("Git")
                        .join("bin")
                        .join("bash.exe"),
                );
            }
            for c in candidates {
                if c.is_file() {
                    return Some(c);
                }
            }
            // Only accept bash.exe on PATH if it is NOT System32's WSL shim.
            if let Some(on_path) = find_on_path("bash.exe") {
                let lower = on_path.to_string_lossy().to_ascii_lowercase();
                if !lower.contains(r"\windows\system32\") {
                    return Some(on_path);
                }
            }
            None
        })
        .clone()
}

#[cfg(windows)]
fn build_builtin_sh_spec() -> Option<ShellLaunchSpec> {
    let exe = find_builtin_busybox()?;
    let mut extra_env = HashMap::new();
    extra_env.insert("LANG".into(), "C.UTF-8".into());
    extra_env.insert("LC_ALL".into(), "C.UTF-8".into());
    extra_env.insert("BB_GLOBBING".into(), "1".into());
    if let Some((profile, history)) = ensure_builtin_shell_profile() {
        extra_env.insert("ENV".into(), profile.to_string_lossy().replace('\\', "/"));
        extra_env.insert(
            "HISTFILE".into(),
            history.to_string_lossy().replace('\\', "/"),
        );
    }
    // Append BusyBox directory at the end of PATH via dedicated env key handled by merge_fresh_windows_path
    // so Windows system/user tools and freshly installed CLIs (codex, node, git) remain discoverable.
    if let Some(parent) = exe.parent() {
        extra_env.insert(
            "RIO_TOOLS_DIR".into(),
            parent.to_string_lossy().into_owned(),
        );
    }
    Some(ShellLaunchSpec {
        program: exe,
        args: vec!["sh".into(), "-i".into()],
        kind: ShellKind::Posix,
        display_name: "sh".into(),
        extra_env,
    })
}

#[cfg(windows)]
fn build_git_bash_spec() -> Option<ShellLaunchSpec> {
    let exe = find_git_bash()?;
    let mut extra_env = HashMap::new();
    extra_env.insert("LANG".into(), "C.UTF-8".into());
    Some(ShellLaunchSpec {
        program: exe,
        args: vec!["--login".into(), "-i".into()],
        kind: ShellKind::Posix,
        display_name: "bash".into(),
        extra_env,
    })
}

#[cfg(windows)]
fn build_powershell_spec() -> ShellLaunchSpec {
    if let Some(pwsh) = find_on_path("pwsh.exe") {
        return ShellLaunchSpec {
            program: pwsh,
            args: vec!["-NoLogo".into()],
            kind: ShellKind::PowerShell,
            display_name: "pwsh".into(),
            extra_env: HashMap::new(),
        };
    }
    if let Some(ps) = find_on_path("powershell.exe") {
        return ShellLaunchSpec {
            program: ps,
            args: vec!["-NoLogo".into()],
            kind: ShellKind::PowerShell,
            display_name: "powershell".into(),
            extra_env: HashMap::new(),
        };
    }
    ShellLaunchSpec {
        program: PathBuf::from(r"C:\Windows\System32\cmd.exe"),
        args: Vec::new(),
        kind: ShellKind::Cmd,
        display_name: "cmd".into(),
        extra_env: HashMap::new(),
    }
}

#[cfg(windows)]
fn find_on_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// On Windows, refresh `PATH` from live HKLM + HKCU Registry entries so tools installed while Rio
/// is already running (e.g. Node.js, `npm i -g @openai/codex`, Git, Python) are recognized in any
/// newly opened terminal tab without restarting Rio.
pub fn refresh_windows_path_in_env(env: &mut HashMap<String, String>) {
    #[cfg(windows)]
    {
        let mut combined: Vec<String> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut push_entries = |raw: &str| {
            for part in raw.split(';') {
                let trimmed = part.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let key = trimmed.trim_end_matches('\\').to_ascii_lowercase();
                if seen.insert(key) {
                    combined.push(trimmed.to_string());
                }
            }
        };

        if let Some(sys) = read_registry_path(
            windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        ) {
            push_entries(&sys);
        }
        if let Some(usr) = read_registry_path(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            "Environment",
        ) {
            push_entries(&usr);
        }

        // Preserve any extra entries inherited from the current process PATH.
        let path_keys: Vec<String> = env
            .keys()
            .filter(|k| k.eq_ignore_ascii_case("PATH"))
            .cloned()
            .collect();
        for k in &path_keys {
            if let Some(v) = env.remove(k) {
                push_entries(&v);
            }
        }
        if let Some(tools_dir) = env.get("RIO_TOOLS_DIR").cloned() {
            push_entries(&tools_dir);
        }

        if !combined.is_empty() {
            env.insert("PATH".into(), combined.join(";"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = env;
    }
}

#[cfg(windows)]
fn read_registry_path(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
) -> Option<String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};

    let sub_w: Vec<u16> = std::ffi::OsStr::new(subkey)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let val_w: Vec<u16> = std::ffi::OsStr::new("Path")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let mut bytes: u32 = 0;

    unsafe {
        let err = RegGetValueW(
            root,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            flags,
            None,
            None,
            Some(&mut bytes),
        );
        if err != ERROR_SUCCESS || bytes < 2 {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        let err2 = RegGetValueW(
            root,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut bytes),
        );
        if err2 != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// Sanitize inherited terminal/multiplexer variables and advertise truecolor xterm-256color.
pub fn sanitized_shell_env(
    base: &HashMap<String, String>,
    working_dir: &str,
) -> HashMap<String, String> {
    let mut env = base.clone();
    for key in STRIPPED_ENV_KEYS {
        env.remove(*key);
    }
    env.insert("TERM".into(), "xterm-256color".into());
    env.insert("COLORTERM".into(), "truecolor".into());
    env.insert("TERM_PROGRAM".into(), "Rio".into());
    if !env.contains_key("LANG") {
        env.insert("LANG".into(), "en_US.UTF-8".into());
    }
    if !working_dir.is_empty() {
        env.insert("PWD".into(), working_dir.to_string());
    }
    env
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClickModifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub cmd: bool,
}

/// Only allow link clicks on single unmodified (or Ctrl/Cmd) clicks without an active selection.
pub fn should_start_link_click(
    click_count: u32,
    mods: ClickModifiers,
    has_selection: bool,
) -> bool {
    if click_count != 1 || has_selection {
        return false;
    }
    !mods.shift && !mods.alt
}

pub fn should_activate_link(
    origin: Option<(f32, f32)>,
    release: (f32, f32),
    click_count: u32,
    mods: ClickModifiers,
    has_selection: bool,
) -> bool {
    let Some((ox, oy)) = origin else {
        return false;
    };
    if !should_start_link_click(click_count, mods, has_selection) {
        return false;
    }
    let dx = release.0 - ox;
    let dy = release.1 - oy;
    (dx * dx + dy * dy).sqrt() <= 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_choice_roundtrip() {
        assert_eq!(ShellChoice::from_pref(""), ShellChoice::Auto);
        assert_eq!(ShellChoice::from_pref("sh"), ShellChoice::BuiltinSh);
        assert_eq!(ShellChoice::from_pref("git-bash"), ShellChoice::GitBash);
        assert_eq!(ShellChoice::from_pref("wsl"), ShellChoice::Wsl);
        assert_eq!(
            ShellChoice::from_pref("powershell"),
            ShellChoice::PowerShell
        );
        assert_eq!(ShellChoice::from_pref("cmd"), ShellChoice::Cmd);
        assert_eq!(ShellChoice::BuiltinSh.as_pref(), "sh");
    }

    #[test]
    fn shell_environment_strips_inherited_wrappers() {
        let mut base = HashMap::new();
        base.insert("PATH".into(), r"C:\Windows\System32".into());
        base.insert("TERM".into(), "screen-256color".into());
        base.insert("TMUX".into(), "/tmp/tmux".into());
        base.insert("WEZTERM_PANE".into(), "1".into());
        base.insert("GHOSTTY_RESOURCES_DIR".into(), "/x".into());

        let env = sanitized_shell_env(&base, r"C:\work");
        assert_eq!(env.get("TERM").map(String::as_str), Some("xterm-256color"));
        assert_eq!(env.get("COLORTERM").map(String::as_str), Some("truecolor"));
        assert_eq!(env.get("TERM_PROGRAM").map(String::as_str), Some("Rio"));
        assert_eq!(env.get("LANG").map(String::as_str), Some("en_US.UTF-8"));
        assert_eq!(env.get("PWD").map(String::as_str), Some(r"C:\work"));
        assert!(!env.contains_key("TMUX"));
        assert!(!env.contains_key("WEZTERM_PANE"));
        assert!(!env.contains_key("GHOSTTY_RESOURCES_DIR"));
    }

    #[test]
    fn link_click_guard_rejects_drag_and_selection() {
        let plain = ClickModifiers::default();
        let ctrl = ClickModifiers {
            ctrl: true,
            ..Default::default()
        };
        let shift = ClickModifiers {
            shift: true,
            ..Default::default()
        };

        assert!(should_start_link_click(1, plain, false));
        assert!(should_start_link_click(1, ctrl, false));
        assert!(!should_start_link_click(2, plain, false));
        assert!(!should_start_link_click(1, plain, true));
        assert!(!should_start_link_click(1, shift, false));

        assert!(should_activate_link(
            Some((100.0, 100.0)),
            (101.0, 101.0),
            1,
            plain,
            false
        ));
        assert!(!should_activate_link(
            Some((100.0, 100.0)),
            (104.0, 100.0),
            1,
            plain,
            false
        ));
        assert!(!should_activate_link(None, (100.0, 100.0), 1, plain, false));
    }
}
