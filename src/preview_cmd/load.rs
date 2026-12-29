//! Reading a file into something the preview can draw, within its limits.

use std::io::Read as _;
use std::path::Path;

use klark_link::files::{credential_like, mb, MAX_FILE_BYTES};

use crate::path_open::{image_format, looks_like_text};

/// Largest image decoded, in pixels. A small file can declare an enormous picture.
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
/// Longest side accepted.
const MAX_IMAGE_SIDE: u32 = 20_000;

pub(super) struct Document {
    /// Type, size and the like, already safe to print.
    pub(super) summary: String,
    pub(super) body: Body,
}

pub(super) enum Body {
    /// Sanitised lines of a text file.
    Text {
        lines: Vec<String>,
        markdown: bool,
    },
    Image(image::RgbaImage),
    /// Why there is nothing to show, or nothing to add to the summary.
    Note(String),
}

/// Makes text from a file safe to draw: tabs become spaces, and control characters (escape
/// sequences start with one) and direction overrides become visible marks.
pub(super) fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut column = 0;
    for c in text.chars() {
        match c {
            '\t' => {
                let spaces = 4 - column % 4;
                out.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
                continue;
            }
            '\u{1b}' => out.push('␛'),
            '\0'..='\u{1f}' => out.push(char::from_u32(0x2400 + c as u32).unwrap_or('·')),
            '\u{7f}' => out.push('␡'),
            '\u{80}'..='\u{9f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}' => out.push('·'),
            other => out.push(other),
        }
        column += 1;
    }
    out
}

fn note(summary: String, why: impl Into<String>) -> Document {
    Document {
        summary,
        body: Body::Note(why.into()),
    }
}

fn kind_by_name(path: &Path) -> &'static str {
    match path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .as_deref()
    {
        Some("pdf") => "PDF document",
        Some("mp4" | "mov" | "mkv" | "webm" | "avi") => "video",
        Some("mp3" | "m4a" | "wav" | "flac" | "ogg") => "audio",
        Some("zip" | "gz" | "tgz" | "xz" | "zst" | "bz2" | "tar" | "7z") => "archive",
        _ => "binary file",
    }
}

fn markdown_name(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
    })
}

fn image(data: &[u8], summary: String, format: &str, kitty: bool) -> Document {
    let reader = || {
        let mut reader =
            image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_IMAGE_SIDE);
        limits.max_image_height = Some(MAX_IMAGE_SIDE);
        limits.max_alloc = Some(MAX_IMAGE_PIXELS * 8);
        reader.limits(limits);
        Ok::<_, std::io::Error>(reader)
    };
    // The header alone gives the size, so an oversized picture is never decoded.
    let dimensions = reader()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok());
    let Some((width, height)) = dimensions else {
        return note(
            format!("{format} image, {summary}"),
            "The image cannot be read.",
        );
    };
    let summary = format!("{format} image, {width} x {height}, {summary}");
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return note(
            summary,
            "Too many pixels to draw (the limit is 40 megapixels).",
        );
    }
    if !kitty {
        return note(summary, "Kitty graphics are off (terminal.kitty_graphics).");
    }
    match reader().ok().and_then(|reader| reader.decode().ok()) {
        Some(decoded) => Document {
            summary,
            body: Body::Image(decoded.into_rgba8()),
        },
        None => note(summary, "The image cannot be decoded."),
    }
}

/// Reads `path`. Never waits on a FIFO or a device, and never reads more than the limit.
pub(super) fn load(path: &Path, kitty: bool) -> Document {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => return note(String::new(), format!("Cannot open: {}", err.kind())),
    };
    if metadata.is_dir() {
        return note("folder".into(), "This is a folder.");
    }
    if !metadata.is_file() {
        return note(
            "special file".into(),
            "Not a regular file (a pipe, a socket or a device); it is not read.",
        );
    }
    let size = metadata.len();
    let human = if size < 1024 {
        format!("{size} bytes")
    } else if size < 1024 * 1024 {
        format!("{} KB", size / 1024)
    } else {
        mb(size)
    };
    let canonical = std::fs::canonicalize(path);
    if credential_like(path) || canonical.as_deref().is_ok_and(credential_like) {
        return note(
            human,
            "This looks like a credential (by its name or folder), so it is not shown.",
        );
    }
    let file = match crate::platform::open_regular_file(path) {
        Ok(file) => file,
        Err(err) => return note(human, format!("Cannot open: {}", err.kind())),
    };
    let mut data = Vec::new();
    if let Err(err) = file.take(MAX_FILE_BYTES + 1).read_to_end(&mut data) {
        return note(human, format!("Cannot read: {}", err.kind()));
    }
    let head = &data[..data.len().min(8 * 1024)];
    let format = image_format(head);
    let text = format.is_none() && looks_like_text(head);
    if data.len() as u64 > MAX_FILE_BYTES {
        let kind = match format {
            Some(format) => format!("{format} image"),
            None if text => "text file".into(),
            None => kind_by_name(path).into(),
        };
        return note(
            format!("{kind}, {human}"),
            format!("Too large to show (the limit is {}).", mb(MAX_FILE_BYTES)),
        );
    }
    if let Some(format) = format {
        return image(&data, human, format, kitty);
    }
    if !text {
        return note(
            format!("{}, {human}", kind_by_name(path)),
            "There is no preview for this kind of file.",
        );
    }
    let content = String::from_utf8_lossy(&data);
    let lines: Vec<String> = content.lines().map(sanitize).collect();
    Document {
        summary: format!("{} lines, {human}", lines.len()),
        body: Body::Text {
            lines,
            markdown: markdown_name(path),
        },
    }
}

#[cfg(test)]
mod tests;
