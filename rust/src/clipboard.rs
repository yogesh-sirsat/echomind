//! Small cross-platform clipboard adapter used by transcript review.

use std::io::Write;
use std::process::{Command, Stdio};

/// Copy text through the host clipboard utility without putting it in a shell command.
pub fn copy_text(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let commands: &[(&str, &[&str])] = &[(
        "powershell",
        &[
            "-NoProfile",
            "-Command",
            "[Console]::In.ReadToEnd() | Set-Clipboard",
        ],
    )];
    #[cfg(target_os = "macos")]
    let commands: &[(&str, &[&str])] = &[("pbcopy", &[])];
    #[cfg(target_os = "linux")]
    let commands: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let commands: &[(&str, &[&str])] = &[];

    for (program, args) in commands {
        let Ok(mut child) = Command::new(program)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            if stdin.write_all(text.as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            }
        }
        if child.wait().is_ok_and(|status| status.success()) {
            return Ok(());
        }
    }
    Err("No working clipboard utility was found (Windows: PowerShell; macOS: pbcopy; Linux: wl-copy, xclip, or xsel).".into())
}
