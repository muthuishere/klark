use super::*;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("klark-path-open-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn found(dir: &Dir, line: &str, on: &str) -> Option<Found> {
    let at = line.find(on).unwrap();
    find(line, at, Some(&dir.0), Some(&dir.0))
}

#[test]
fn relative_home_and_line_suffixes_resolve() {
    let dir = Dir::new("relative");
    let file = dir.file("src/main.rs", b"fn main() {}\n");
    for (line, on, number, column) in [
        ("see src/main.rs now", "main", None, None),
        ("error at src/main.rs:12", "main", Some(12), None),
        ("  --> src/main.rs:12:5", "12", Some(12), Some(5)),
        ("src/main.rs:3:fn main() {}", "src", Some(3), None),
        ("(src/main.rs).", "main", None, None),
        ("open ~/src/main.rs, then", "~", None, None),
        ("--file=src/main.rs", "src", None, None),
        ("[main](src/main.rs)", "src/", None, None),
        ("+++ b/src/main.rs", "main", None, None),
    ] {
        let found = found(&dir, line, on).unwrap_or_else(|| panic!("{line}"));
        assert_eq!(found.path, file, "{line}");
        assert_eq!((found.line, found.column), (number, column), "{line}");
        assert_eq!(found.kind, PanePathKind::File);
    }
}

#[test]
fn quoted_and_escaped_paths_keep_their_spaces() {
    let dir = Dir::new("quoted");
    let file = dir.file("my notes.md", b"# notes\n");
    let line = "wrote \"my notes.md\":7 done";
    let hit = found(&dir, line, "notes").unwrap();
    assert_eq!(hit.path, file);
    assert_eq!(hit.line, Some(7));
    assert_eq!(&line[hit.range], "my notes.md");
    assert_eq!(
        found(&dir, "cat my\\ notes.md", "notes").unwrap().path,
        file
    );
    assert_eq!(
        found(&dir, "don't miss 'my notes.md'", "my").unwrap().path,
        file
    );
}

#[test]
fn text_that_names_nothing_is_not_a_path() {
    let dir = Dir::new("missing");
    assert_eq!(found(&dir, "see src/nothing.rs here", "nothing"), None);
    assert_eq!(found(&dir, "a . b", "."), None);
    assert_eq!(found(&dir, "go to https://example.com/a", "example"), None);
}

#[test]
fn directories_images_and_binaries_are_told_apart() {
    let dir = Dir::new("kinds");
    dir.file("assets/logo.png", b"\x89PNG\r\n\x1a\n....");
    dir.file("data.bin", b"\0\x01\x02");
    assert_eq!(
        found(&dir, "ls assets", "assets").unwrap().kind,
        PanePathKind::Dir
    );
    assert_eq!(
        found(&dir, "assets/logo.png", "logo").unwrap().kind,
        PanePathKind::Image
    );
    assert_eq!(
        found(&dir, "data.bin", "data").unwrap().kind,
        PanePathKind::Other
    );
}

#[test]
fn file_urls_resolve_only_for_this_machine() {
    assert_eq!(
        file_url_path("file:///tmp/a%20b.txt", None).as_deref(),
        Some("/tmp/a b.txt")
    );
    assert_eq!(
        file_url_path("file://box/etc/hosts", Some("box")).as_deref(),
        Some("/etc/hosts")
    );
    assert_eq!(
        file_url_path("file://elsewhere/etc/hosts", Some("box")),
        None
    );
    assert_eq!(
        file_url_path("file:///C:/x.txt", None).as_deref(),
        Some("C:/x.txt")
    );
    assert_eq!(expand("\\\\host\\share", None, None, None), None);
}

#[test]
fn programs_and_scripts_are_never_opened() {
    let dir = Dir::new("run");
    for name in [
        "a.sh",
        "a.command",
        "a.bat",
        "a.cmd",
        "a.ps1",
        "a.exe",
        "a.scpt",
        "a.desktop",
        "a.jar",
        "a.EXE",
        "a.exe.",
        "a.py",
        "a.js",
        "a.terminal",
        "a.webloc",
    ] {
        assert!(!safe_to_open(&dir.file(name, b"x")), "{name}");
    }
    assert!(safe_to_open(&dir.file("a.txt", b"x")));
    assert!(safe_to_open(&dir.file("README", b"x")));
    std::fs::create_dir_all(dir.0.join("Tool.app")).unwrap();
    assert!(!safe_to_open(&dir.0.join("Tool.app")));
    assert!(safe_to_open(&dir.0));
}

#[cfg(unix)]
#[test]
fn execute_bits_and_links_to_programs_are_never_opened() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = Dir::new("exec");
    let program = dir.file("notes.txt", b"#!/bin/sh\n");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!safe_to_open(&program));
    let script = dir.file("evil.sh", b"x");
    let link = dir.0.join("innocent.txt");
    std::os::unix::fs::symlink(&script, &link).unwrap();
    assert!(!safe_to_open(&link));
}

#[cfg(unix)]
#[test]
fn a_fifo_is_classified_without_being_waited_on() {
    let dir = Dir::new("fifo");
    let path = dir.0.join("pipe");
    let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    assert_eq!(classify(&path), Some((PanePathKind::Other, false)));
    assert!(sniff(&path).is_err());
}
