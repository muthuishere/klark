use std::path::PathBuf;

use super::*;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("klark-preview-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn why(document: &Document) -> &str {
    match &document.body {
        Body::Note(why) => why,
        _ => "shown",
    }
}

#[test]
fn escape_sequences_in_a_file_are_defused() {
    let dir = Dir::new("escape");
    let file = dir.file(
        "evil.txt",
        "a\x1b]52;c;aGk=\x07b\x1b[2J\r\n\tc\u{202e}d\u{9b}31m".as_bytes(),
    );
    let Body::Text { lines, .. } = load(&file, true).body else {
        panic!("text");
    };
    assert_eq!(lines, ["a␛]52;c;aGk=␇b␛[2J", "    c·d·31m"]);
    assert!(lines.iter().all(|line| !line.chars().any(char::is_control)));
}

#[test]
fn oversized_binary_and_credential_files_are_not_shown() {
    let dir = Dir::new("limits");
    let big = dir.0.join("big.log");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MAX_FILE_BYTES + 1)
        .unwrap();
    assert!(why(&load(&big, true)).starts_with("Too large"));
    let binary = dir.file("clip.mp4", b"\0\0\0\x18ftyp");
    assert!(load(&binary, true).summary.starts_with("video"));
    let secret = dir.file(".env", b"A=1\n");
    assert!(why(&load(&secret, true)).contains("credential"));
}

#[cfg(unix)]
#[test]
fn a_fifo_or_a_link_to_a_secret_is_not_read() {
    let dir = Dir::new("special");
    let fifo = dir.0.join("pipe");
    let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    assert!(why(&load(&fifo, true)).starts_with("Not a regular file"));
    let secret = dir.file("id_ed25519", b"key");
    let link = dir.0.join("notes.txt");
    std::os::unix::fs::symlink(secret, &link).unwrap();
    assert!(why(&load(&link, true)).contains("credential"));
}

#[test]
fn every_advertised_image_format_decodes() {
    let dir = Dir::new("formats");
    for name in ["a.png", "a.jpg", "a.gif", "a.webp"] {
        let path = dir.0.join(name);
        image::RgbImage::new(5, 4).save(&path).unwrap();
        let document = load(&path, true);
        assert!(
            matches!(&document.body, Body::Image(image) if image.dimensions() == (5, 4)),
            "{name}: {}",
            document.summary
        );
    }
}

#[test]
fn images_are_sized_from_the_header_before_decoding() {
    let dir = Dir::new("image");
    let small = dir.0.join("small.png");
    image::RgbaImage::new(3, 2).save(&small).unwrap();
    let document = load(&small, true);
    assert!(matches!(&document.body, Body::Image(image) if image.dimensions() == (3, 2)));
    assert!(document.summary.starts_with("PNG image, 3 x 2"));
    assert!(why(&load(&small, false)).starts_with("Kitty graphics are off"));
    // A GIF header that declares 10000 x 10000 and holds no pixels.
    let huge = dir.file("huge.gif", b"GIF89a\x10\x27\x10\x27\x00\x00\x00");
    let document = load(&huge, true);
    assert!(
        !matches!(document.body, Body::Image(_)),
        "{}",
        document.summary
    );
}
