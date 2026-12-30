//! Cross-platform clipboard copy and auto-paste delivery.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default)]
pub struct DeliveryOutcome {
    pub latency_ms: f32,
    pub copied: bool,
    pub pasted: bool,
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn wait_with_timeout(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Result<std::process::ExitStatus, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("timeout after {}ms", timeout.as_millis()));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[cfg(target_os = "linux")]
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut last_err;

    // 1. Wayland standard wl-copy (if installed)
    match Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let write_ok = child
                .stdin
                .take()
                .map(|mut stdin| stdin.write_all(text.as_bytes()).is_ok())
                .unwrap_or(false);
            if write_ok {
                match wait_with_timeout(&mut child, Duration::from_secs(2)) {
                    Ok(status) if status.success() => return Ok(()),
                    Ok(status) => last_err = format!("wl-copy exit={status}"),
                    Err(e) => last_err = format!("wl-copy: {e}"),
                }
            } else {
                let _ = child.kill();
                let _ = child.wait();
                last_err = "wl-copy stdin write failed".to_string();
            }
        }
        Err(e) => last_err = format!("wl-copy: {e}"),
    }

    // 2. KDE Plasma native Klipper D-Bus (qdbus6 / qdbus)
    for bin in ["qdbus6", "qdbus"] {
        match Command::new(bin)
            .args(["org.kde.klipper", "/klipper", "setClipboardContents", text])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last_err = format!("{bin} klipper exit={status}"),
            Err(e) => last_err = format!("{bin}: {e}"),
        }
    }

    // 3. X11 / XWayland fallbacks (prefer xsel before xclip; bound wait to prevent hang)
    let x_candidates: &[(&str, &[&str])] = &[
        ("xsel", &["--clipboard", "--input"]),
        ("xclip", &["-selection", "clipboard"]),
    ];
    for (bin, args) in x_candidates {
        match Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                let write_ok = child
                    .stdin
                    .take()
                    .map(|mut stdin| stdin.write_all(text.as_bytes()).is_ok())
                    .unwrap_or(false);
                if write_ok {
                    match wait_with_timeout(&mut child, Duration::from_millis(1500)) {
                        Ok(status) if status.success() => return Ok(()),
                        Ok(status) => last_err = format!("{bin} exit={status}"),
                        Err(e) => last_err = format!("{bin}: {e}"),
                    }
                } else {
                    let _ = child.kill();
                    let _ = child.wait();
                    last_err = format!("{bin} stdin write failed");
                }
            }
            Err(e) => last_err = format!("{bin}: {e}"),
        }
    }

    Err(format!("クリップボードへのコピーに失敗: {last_err}"))
}

#[cfg(target_os = "linux")]
fn try_auto_paste_linux() -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // Yield briefly so Klipper / Wayland clipboard owner settles before Ctrl+V is injected.
    std::thread::sleep(Duration::from_millis(55));

    // On Wayland, prefer native XDG RemoteDesktop Portal first (works on KDE Plasma 6 & GNOME
    // without external binaries and avoids XWayland-only tools returning false success).
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        match crate::wayland_paste::paste_ctrl_v() {
            Ok(()) => {
                eprintln!("[ohv-paste] Ctrl+V sent via RemoteDesktop portal");
                return true;
            }
            Err(err) => {
                eprintln!("[ohv-paste] RemoteDesktop portal unavailable: {err}");
            }
        }
    }

    let direct_cmds: &[(&str, &[&str])] = &[
        ("wtype", &["-M", "ctrl", "-k", "v", "-m", "ctrl"]),
        ("ydotool", &["key", "29:1", "47:1", "47:0", "29:0"]),
        ("xdotool", &["key", "--clearmodifiers", "ctrl+v"]),
    ];
    for (bin, args) in direct_cmds {
        if let Ok(status) = Command::new(bin)
            .args(*args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if status.success() {
                return true;
            }
        }
    }

    if let Ok(mut child) = Command::new("dotool")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"key ctrl+v\n");
        }
        if let Ok(status) = wait_with_timeout(&mut child, Duration::from_secs(2)) {
            if status.success() {
                return true;
            }
        }
    }

    if std::env::var_os("WAYLAND_DISPLAY").is_none() && crate::wayland_paste::paste_ctrl_v().is_ok()
    {
        return true;
    }

    false
}

/// Saves the last transcript to a local recovery file when paste could not be injected.
pub fn save_recovery_text(text: &str) {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("openhinovoice");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("recovery_last.txt"), text);
}

#[cfg(target_os = "windows")]
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // Pure clipboard write (UTF-8) — never injects Ctrl+V into the focused window.
    let mut child = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; [Console]::In.ReadToEnd() | Set-Clipboard",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Windows クリップボード起動に失敗: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Windows クリップボード書込に失敗: {e}"))?;
    }
    let status = wait_with_timeout(&mut child, Duration::from_secs(3))
        .map_err(|e| format!("Windows クリップボード設定に失敗: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Windows クリップボード設定に失敗 (exit={status})"))
    }
}

#[cfg(target_os = "macos")]
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("/usr/bin/pbcopy")
        .env("LC_CTYPE", "UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("macOS クリップボード起動に失敗 (pbcopy): {e}"))?;

    let write_ok = child
        .stdin
        .take()
        .map(|mut stdin| stdin.write_all(text.as_bytes()).is_ok())
        .unwrap_or(false);
    if !write_ok {
        let _ = child.kill();
        let _ = child.wait();
        return Err("macOS クリップボード書込に失敗 (pbcopy stdin)".to_string());
    }

    let status = wait_with_timeout(&mut child, Duration::from_secs(2))
        .map_err(|e| format!("macOS クリップボード設定に失敗 (pbcopy): {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "macOS クリップボード設定に失敗 (pbcopy exit={status})"
        ))
    }
}

/// Marker stored in `kCGEventSourceUserData` so the macOS `CGEventTap` global hotkey
/// listener ignores synthetic `Cmd+V` events posted by [`try_auto_paste_macos`].
#[cfg(target_os = "macos")]
pub(crate) const SYNTHETIC_PASTE_EVENT_TAG: i64 = 0x4F48_5650_4153_5445;

#[cfg(target_os = "macos")]
fn try_auto_paste_macos() -> bool {
    use std::ffi::c_void;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *const c_void;
    type CGEventFlags = u64;
    type CGEventField = u32;
    type CGKeyCode = u16;
    type CGEventTapLocation = u32;

    const K_CG_HID_EVENT_TAP: CGEventTapLocation = 0;
    const K_CG_EVENT_FLAG_MASK_COMMAND: CGEventFlags = 0x0010_0000;
    const K_CG_EVENT_SOURCE_USER_DATA: CGEventField = 42;
    const K_VK_ANSI_V: CGKeyCode = 9;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: CGKeyCode,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventSetFlags(event: CGEventRef, flags: CGEventFlags);
        fn CGEventSetIntegerValueField(event: CGEventRef, field: CGEventField, value: i64);
        fn CGEventPost(tap: CGEventTapLocation, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    if unsafe { AXIsProcessTrusted() } == 0 {
        eprintln!("[ohv-paste] Accessibility permission not granted; skipped Cmd+V auto-paste");
        return false;
    }

    unsafe {
        let key_down = CGEventCreateKeyboardEvent(std::ptr::null(), K_VK_ANSI_V, true);
        let key_up = CGEventCreateKeyboardEvent(std::ptr::null(), K_VK_ANSI_V, false);
        if key_down.is_null() || key_up.is_null() {
            if !key_down.is_null() {
                CFRelease(key_down);
            }
            if !key_up.is_null() {
                CFRelease(key_up);
            }
            return false;
        }
        CGEventSetFlags(key_down, K_CG_EVENT_FLAG_MASK_COMMAND);
        CGEventSetFlags(key_up, K_CG_EVENT_FLAG_MASK_COMMAND);
        CGEventSetIntegerValueField(
            key_down,
            K_CG_EVENT_SOURCE_USER_DATA,
            SYNTHETIC_PASTE_EVENT_TAG,
        );
        CGEventSetIntegerValueField(
            key_up,
            K_CG_EVENT_SOURCE_USER_DATA,
            SYNTHETIC_PASTE_EVENT_TAG,
        );
        CGEventPost(K_CG_HID_EVENT_TAP, key_down);
        CGEventPost(K_CG_HID_EVENT_TAP, key_up);
        CFRelease(key_down);
        CFRelease(key_up);
    }
    true
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub fn copy_to_clipboard(_text: &str) -> Result<(), String> {
    Ok(())
}

/// Copies and optionally auto-pastes formatted text, returning delivery outcome and latency in ms.
pub fn deliver_text(
    text: &str,
    auto_copy: bool,
    auto_paste: bool,
) -> Result<DeliveryOutcome, String> {
    if !auto_copy && !auto_paste {
        return Ok(DeliveryOutcome::default());
    }
    let t0 = Instant::now();
    #[cfg(target_os = "windows")]
    {
        let mut copied = false;
        if auto_copy {
            copy_to_clipboard(text)?;
            copied = true;
        }
        let mut pasted = false;
        if auto_paste {
            let injector = ohv_win_io::FastInjector::default();
            let _report = injector.inject(text);
            pasted = true;
        }
        return Ok(DeliveryOutcome {
            latency_ms: t0.elapsed().as_secs_f32() * 1000.0,
            copied,
            pasted,
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        copy_to_clipboard(text)?;
        let mut pasted = false;
        #[cfg(target_os = "linux")]
        if auto_paste {
            pasted = try_auto_paste_linux();
        }
        #[cfg(target_os = "macos")]
        if auto_paste {
            pasted = try_auto_paste_macos();
        }

        Ok(DeliveryOutcome {
            latency_ms: t0.elapsed().as_secs_f32() * 1000.0,
            copied: true,
            pasted,
        })
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn wait_with_timeout_kills_hanging_child() {
        let mut child = Command::new("sleep")
            .arg("5")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn sleep");
        let res = wait_with_timeout(&mut child, Duration::from_millis(50));
        assert!(res.is_err());
    }
}
