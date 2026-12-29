//! `--shell`: which shell runs a feed's commands (the source, `--diff` and
//! `--filter`). Without it a feed runs through the platform default (`$SHELL`
//! on Unix, `%COMSPEC%` on Windows), as every saved feed does. Pure: the
//! platform is passed in, so both sides are tested on any host.

use base64::Engine;

/// What a shell's command line looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cmd,
    PowerShell,
    /// Anything else: `<shell> -c <command>`.
    Posix,
}

/// The file name of `shell` without `.exe`, lower case.
fn stem(shell: &str) -> String {
    let name = shell.rsplit(['/', '\\']).next().unwrap_or(shell);
    let name = name.to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

pub fn kind(shell: Option<&str>, windows: bool) -> Kind {
    match shell.map(stem).as_deref() {
        None if windows => Kind::Cmd,
        Some("cmd") => Kind::Cmd,
        Some("powershell" | "pwsh") => Kind::PowerShell,
        _ => Kind::Posix,
    }
}

/// A `--shell` value as the definition stores it. `None` is the platform
/// default, so `--shell cmd` on Windows is the same feed as no `--shell`.
/// Bare names are lower-cased without `.exe`; a path is kept as given.
pub fn normalize(value: &str, windows: bool) -> Result<Option<String>, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("--shell needs cmd, powershell, pwsh or a path".into());
    }
    let bare = !value.contains(['/', '\\']);
    let name = stem(value);
    if name == "cmd" && !windows {
        return Err(format!("--shell {value}: cmd is a Windows shell"));
    }
    if !bare {
        return Ok(Some(value.to_string()));
    }
    if name == "cmd" {
        return Ok(None);
    }
    if name == "powershell" || name == "pwsh" {
        return Ok(Some(name));
    }
    Ok(Some(value.to_string()))
}

/// The script PowerShell runs for `command`: UTF-8 in and out (Windows
/// PowerShell otherwise writes the OEM code page), no progress records, and
/// the last command's exit code (PowerShell alone turns every failure into
/// 1, which would hide what a poll or a filter returned).
pub fn powershell_script(command: &str) -> String {
    format!(
        "$ProgressPreference = 'SilentlyContinue'\n\
         $klarkUtf8 = New-Object System.Text.UTF8Encoding $false\n\
         try {{ [Console]::InputEncoding = $klarkUtf8 }} catch {{}}\n\
         try {{ [Console]::OutputEncoding = $klarkUtf8 }} catch {{}}\n\
         $OutputEncoding = $klarkUtf8\n\
         {command}\n\
         if (-not $?) {{ if ($LASTEXITCODE) {{ exit $LASTEXITCODE }}; exit 1 }}\n\
         exit 0\n"
    )
}

/// PowerShell's arguments for `command`. Encoded, so no quoting layer between
/// klark and PowerShell touches it; `-OutputFormat Text` keeps errors on
/// stderr readable (an encoded command otherwise writes them as XML).
pub fn powershell_args(command: &str) -> Vec<String> {
    let utf16: Vec<u8> = powershell_script(command)
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    [
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-OutputFormat",
        "Text",
        "-EncodedCommand",
    ]
    .into_iter()
    .map(String::from)
    .chain([base64::engine::general_purpose::STANDARD.encode(utf16)])
    .collect()
}

/// One path as an argument inside a command line of this shell.
pub fn quote(kind: Kind, path: &str) -> String {
    match kind {
        // A Windows path cannot hold a double quote.
        Kind::Cmd => format!("\"{path}\""),
        Kind::PowerShell => format!("'{}'", path.replace('\'', "''")),
        Kind::Posix => format!("'{}'", path.replace('\'', r"'\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind(None, true), Kind::Cmd);
        assert_eq!(kind(None, false), Kind::Posix);
        assert_eq!(kind(Some("pwsh"), false), Kind::PowerShell);
        let full = r"C:\Windows\System32\WindowsPowerShell\v1.0\PowerShell.EXE";
        assert_eq!(kind(Some(full), true), Kind::PowerShell);
        assert_eq!(kind(Some("/bin/bash"), false), Kind::Posix);
    }

    #[test]
    fn cmd_on_windows_is_the_default_feed() {
        assert_eq!(normalize("cmd", true), Ok(None));
        assert_eq!(normalize("CMD.exe", true), Ok(None));
        assert_eq!(
            normalize("PowerShell.exe", true),
            Ok(Some("powershell".into()))
        );
        assert_eq!(normalize("pwsh", false), Ok(Some("pwsh".into())));
        assert_eq!(normalize("bash", false), Ok(Some("bash".into())));
        assert!(normalize("cmd", false).is_err());
        assert!(normalize("  ", true).is_err());
        let path = r"C:\Program Files\Git\bin\bash.exe";
        assert_eq!(normalize(path, true), Ok(Some(path.into())));
    }

    #[test]
    fn powershell_gets_the_command_encoded_with_utf8_and_exit_code() {
        let args = powershell_args("Write-Output 'héllo'");
        assert_eq!(args[args.len() - 2], "-EncodedCommand");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&args[args.len() - 1])
            .unwrap();
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let script = String::from_utf16(&units).unwrap();
        assert!(script.contains("\nWrite-Output 'héllo'\n"), "{script}");
        assert!(script.contains("[Console]::OutputEncoding"), "{script}");
        assert!(script.contains("exit $LASTEXITCODE"), "{script}");
    }

    #[test]
    fn paths_are_quoted_for_their_shell() {
        assert_eq!(quote(Kind::Cmd, r"C:\a b\it's"), r#""C:\a b\it's""#);
        assert_eq!(quote(Kind::PowerShell, "a b's"), "'a b''s'");
        assert_eq!(quote(Kind::Posix, "it's"), r"'it'\''s'");
    }
}
