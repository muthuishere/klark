//! Paths printed in panes (ADR 0017): finding them in a line of text, and what one is on
//! disk. The text half is pure; the filesystem half is called off the server's UI loop.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::api::schema::PanePathKind;

/// Longest path text considered, in bytes.
const MAX_PATH_TEXT: usize = 4096;
/// Most spellings of the clicked text that are tried against the filesystem.
const MAX_CANDIDATES: usize = 16;
/// Bytes read from a file to tell text from binary and to recognise images.
const SNIFF_BYTES: usize = 8 * 1024;

/// One way of reading the clicked text as a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    /// The bytes of the line this reading covers, line suffix included.
    pub range: Range<usize>,
}

/// A path that exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub kind: PanePathKind,
    pub openable: bool,
    pub range: Range<usize>,
}

fn is_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '│' | '┃' | '║' | '|' | '<' | '>')
}

/// The whitespace-delimited run around `at`. A backslash keeps a following space.
fn token_around(text: &str, at: usize) -> Option<Range<usize>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let index = chars
        .iter()
        .position(|(byte, c)| at < byte + c.len_utf8())?;
    let splits = |i: usize| {
        is_separator(chars[i].1) && !(chars[i].1 == ' ' && i > 0 && chars[i - 1].1 == '\\')
    };
    if splits(index) {
        return None;
    }
    let start = (0..index)
        .rev()
        .take_while(|&i| !splits(i))
        .last()
        .unwrap_or(index);
    let end = (index..chars.len())
        .take_while(|&i| !splits(i))
        .last()
        .unwrap_or(index);
    Some(chars[start].0..chars[end].0 + chars[end].1.len_utf8())
}

/// The quoted text around `at`, without the quotes. A quote opens only at the start of a
/// word, so an apostrophe inside one is not taken for a quote.
fn quoted_around(text: &str, at: usize) -> Option<Range<usize>> {
    let opens = |before: Option<char>| {
        before.is_none_or(|c| is_separator(c) || matches!(c, '(' | '[' | '{' | '=' | ':' | ','))
    };
    let mut from = 0;
    while let Some(offset) = text[from..].find(['"', '\'', '`']) {
        let open = from + offset;
        let quote = text[open..].chars().next()?;
        from = open + 1;
        if !opens(text[..open].chars().next_back()) {
            continue;
        }
        let Some(length) = text[from..].find(quote) else {
            continue;
        };
        let close = from + length;
        if (open..=close).contains(&at) && length > 0 {
            return Some(open + 1..close);
        }
        from = close + 1;
    }
    None
}

/// `rest` as `:line[:column]`, ignoring anything after a further colon.
fn line_suffix(rest: &str) -> Option<(u32, Option<u32>, usize)> {
    let number = |text: &str| -> Option<(u32, usize)> {
        let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        Some((text.get(..digits)?.parse().ok()?, digits))
    };
    let (line, line_len) = number(rest.strip_prefix(':')?)?;
    let mut used = 1 + line_len;
    let column = rest[used..]
        .strip_prefix(':')
        .and_then(number)
        .map(|(column, len)| {
            used += 1 + len;
            column
        });
    let next = rest[used..].chars().next();
    if next.is_some_and(char::is_alphanumeric) {
        return None;
    }
    Some((line, column, used))
}

/// Trims quotes and brackets around a token and sentence punctuation after it.
fn trimmed(text: &str, range: Range<usize>) -> Range<usize> {
    let slice = &text[range.clone()];
    let head = slice.len()
        - slice
            .trim_start_matches(['"', '\'', '`', '(', '[', '{', '*'])
            .len();
    let kept = slice[head..]
        .trim_end_matches([
            '"', '\'', '`', ')', ']', '}', '.', ',', ';', ':', '!', '?', '*',
        ])
        .len();
    range.start + head..range.start + head + kept
}

/// Splits a span into path and line suffix, and adds the readings it allows.
fn push_candidate(out: &mut Vec<Candidate>, text: &str, span: Range<usize>, at: usize) {
    if span.is_empty() || span.len() > MAX_PATH_TEXT {
        return;
    }
    let slice = &text[span.clone()];
    let mut readings = Vec::new();
    // `path:12`, `path:12:5`, and grep's `path:12:matched text`.
    let suffix = slice
        .match_indices(':')
        .find_map(|(colon, _)| line_suffix(&slice[colon..]).map(|parsed| (colon, parsed)));
    if let Some((colon, (line, column, used))) = suffix {
        readings.push(Candidate {
            path: slice[..colon].to_owned(),
            line: Some(line),
            column,
            range: span.start..span.start + colon + used,
        });
    }
    readings.push(Candidate {
        path: slice.to_owned(),
        line: None,
        column: None,
        range: span,
    });
    for mut candidate in readings {
        candidate.path = candidate.path.replace("\\ ", " ");
        let path = candidate.path.as_str();
        let empty = matches!(path, "" | "." | ".." | "/" | "-" | "\\");
        let web = path.contains("://") && !path.starts_with("file://");
        if empty || web || !candidate.range.contains(&at) || out.contains(&candidate) {
            continue;
        }
        out.push(candidate);
    }
}

/// The readings of the text at byte `at` of `text`, most specific first.
pub(crate) fn candidates(text: &str, at: usize) -> Vec<Candidate> {
    let mut spans = Vec::new();
    if let Some(quoted) = quoted_around(text, at) {
        spans.push(quoted);
    }
    if let Some(token) = token_around(text, at) {
        // A web link is the link handling's business, whatever else the token holds.
        let word = &text[token.clone()];
        if word.contains("://") && !word.contains("file://") {
            return Vec::new();
        }
        let core = trimmed(text, token.clone());
        spans.push(token.clone());
        spans.push(core.clone());
        let inner = &text[core.clone()];
        // `--file=path`, `[text](path)`, `see(path`.
        for marker in ["=", "](", "(", "["] {
            if let Some(found) = inner.find(marker) {
                spans.push(trimmed(text, core.start + found + marker.len()..core.end));
            }
        }
        // The two sides of a diff header.
        if inner.starts_with("a/") || inner.starts_with("b/") {
            spans.push(core.start + 2..core.end);
        }
    }
    let mut out = Vec::new();
    for span in spans {
        push_candidate(&mut out, text, span, at);
    }
    // `"a file.rs":12` carries its line after the closing quote.
    if let Some(quoted) = quoted_around(text, at) {
        if let Some((line, column, _)) = line_suffix(&text[(quoted.end + 1).min(text.len())..]) {
            if let Some(first) = out.iter_mut().find(|c| c.range == quoted) {
                first.line = Some(line);
                first.column = column;
            }
        }
    }
    out.truncate(MAX_CANDIDATES);
    out
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(hex) = text.get(i + 1..i + 3) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// The local path of a `file://` URL. A URL naming another host is not ours to open.
pub(crate) fn file_url_path(url: &str, hostname: Option<&str>) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let slash = rest.find('/')?;
    let host = &rest[..slash];
    let local = host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || hostname.is_some_and(|name| host.eq_ignore_ascii_case(name));
    if !local {
        return None;
    }
    let path = rest[slash..].split(['?', '#']).next()?;
    let path = percent_decode(path)?;
    // `file:///C:/x` is `C:/x`.
    let bytes = path.as_bytes();
    if bytes.len() > 2 && bytes[0] == b'/' && bytes[2] == b':' && bytes[1].is_ascii_alphabetic() {
        return Some(path[1..].to_owned());
    }
    Some(path)
}

/// Where Windows would go for a path with two leading separators of either kind, or a
/// `\??\` prefix: `server\share`, or the device or drive after `\\?\` and `\\.\`.
fn network_root(path: &str) -> Option<String> {
    let separator = |c: char| c == '/' || c == '\\';
    let mut chars = path.chars();
    let (first, second) = (chars.next()?, chars.next()?);
    let rest = if separator(first) && separator(second) {
        &path[2..]
    } else if separator(first) && path[1..].starts_with("??") {
        &path[1..]
    } else {
        return None;
    };
    let mut parts = rest.split(separator);
    let head = parts.next().unwrap_or_default();
    let next = parts.next().unwrap_or_default();
    let root = match head {
        "?" | "." | "??" if next.eq_ignore_ascii_case("UNC") => format!(
            "{}\\{}",
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default()
        ),
        _ => format!("{head}\\{next}"),
    };
    Some(root.to_lowercase())
}

/// Whether Windows may look up `full`, which `text` named from the folder `cwd`. Looking a
/// network path up sends the user's credentials to its host, so text never leads to one:
/// only a name read from a pane that is already on that share does.
pub(crate) fn windows_may_look_up(text: &str, full: &str, cwd: Option<&str>) -> bool {
    // `~///host` and `~/\\host` would replace the home folder instead of extending it.
    let past_home = text
        .strip_prefix('~')
        .and_then(|rest| rest.strip_prefix(['/', '\\']));
    if past_home.is_some_and(|rest| rest.starts_with(['/', '\\'])) || network_root(text).is_some() {
        return false;
    }
    match network_root(full) {
        None => true,
        Some(root) => !text.starts_with('~') && cwd.and_then(network_root) == Some(root),
    }
}

/// Whether `path`, written in full, is on the network share that `cwd` is already on.
pub(crate) fn on_the_same_share(path: &str, cwd: &str) -> bool {
    network_root(path).is_some_and(|root| network_root(cwd) == Some(root))
}

/// The absolute path a candidate names, seen from a pane whose directory is `cwd`.
/// Network share paths are refused: merely looking one up sends credentials to its host.
pub(crate) fn expand(
    text: &str,
    cwd: Option<&Path>,
    home: Option<&Path>,
    hostname: Option<&str>,
) -> Option<PathBuf> {
    let text = if text.starts_with("file://") {
        file_url_path(text, hostname)?
    } else {
        text.to_owned()
    };
    if text.is_empty() || text.contains('\0') || text.starts_with("\\\\") {
        return None;
    }
    let path = if text == "~" {
        home?.to_path_buf()
    } else if let Some(rest) = text.strip_prefix("~/") {
        home?.join(rest)
    } else {
        PathBuf::from(&text)
    };
    let path = if path.is_absolute() {
        path
    } else {
        cwd?.join(path)
    };
    let cwd = cwd.map(Path::to_string_lossy);
    if cfg!(windows) && !windows_may_look_up(&text, &path.to_string_lossy(), cwd.as_deref()) {
        return None;
    }
    Some(path)
}

/// The image format a file starts like, among those the preview draws.
pub(crate) fn image_format(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("PNG")
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("JPEG")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("GIF")
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("WebP")
    } else {
        None
    }
}

/// Whether the start of a file reads as text.
pub(crate) fn looks_like_text(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // A character cut in half by the sniffed length, or a stray byte in a text file.
        Err(error) => {
            error.valid_up_to() + 4 > head.len() || {
                let lossy = String::from_utf8_lossy(head);
                let bad = lossy.matches('\u{fffd}').count();
                bad * 20 < head.len()
            }
        }
    }
}

/// The file's first bytes. Only regular files are read: a FIFO or a device would hang or
/// never end.
pub(crate) fn sniff(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
    let file = crate::platform::open_regular_file(path)?;
    let mut head = Vec::new();
    file.take(SNIFF_BYTES as u64).read_to_end(&mut head)?;
    Ok(head)
}

/// Extensions the default app only ever shows. Anything else may run when opened.
const OPENABLE_EXTENSIONS: &[&str] = &[
    "txt", "text", "md", "markdown", "rst", "log", "csv", "tsv", "json", "jsonl", "yaml", "yml",
    "toml", "ini", "cfg", "conf", "xml", "html", "htm", "css", "scss", "diff", "patch", "lock",
    "rs", "go", "c", "h", "cc", "cpp", "hpp", "cs", "java", "kt", "swift", "m", "mm", "ts", "tsx",
    "jsx", "zig", "sql", "proto", "svelte", "vue", "pdf", "png", "jpg", "jpeg", "gif", "webp",
    "bmp", "tiff", "tif", "heic", "svg", "ico", "mp3", "m4a", "wav", "flac", "ogg", "mp4", "mov",
    "mkv", "webm", "avi", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf",
    "pages", "numbers", "key", "epub",
];

fn extension_opens_safely(path: &Path) -> bool {
    // Windows drops trailing dots and spaces when it resolves a name.
    let name = path
        .file_name()
        .map(|name| {
            name.to_string_lossy()
                .trim_end_matches(['.', ' '])
                .to_owned()
        })
        .unwrap_or_default();
    match Path::new(&name).extension() {
        Some(extension) => {
            let extension = extension.to_string_lossy().to_ascii_lowercase();
            OPENABLE_EXTENSIONS.contains(&extension.as_str())
        }
        None => !name.contains(':'),
    }
}

/// Whether handing `path` to the system's default app can only show it. Never true for
/// anything that could run: an executable bit, a script or program extension, an app
/// bundle. A symlink is judged by its name and by its target.
pub(crate) fn safe_to_open(path: &Path) -> bool {
    let Ok(target) = std::fs::canonicalize(path) else {
        return false;
    };
    let Ok(metadata) = std::fs::metadata(&target) else {
        return false;
    };
    if metadata.is_dir() {
        // A directory with an extension may be a bundle (`.app`, `.workflow`).
        let plain = |path: &Path| path.extension().is_none();
        return plain(path) && plain(&target);
    }
    metadata.is_file()
        && !crate::platform::has_execute_bit(&metadata)
        && extension_opens_safely(path)
        && extension_opens_safely(&target)
}

/// What `path` is, or `None` when it does not exist.
pub(crate) fn classify(path: &Path) -> Option<(PanePathKind, bool)> {
    let metadata = std::fs::metadata(path).ok()?;
    let kind = if metadata.is_dir() {
        PanePathKind::Dir
    } else if !metadata.is_file() {
        PanePathKind::Other
    } else {
        match sniff(path) {
            Ok(head) if image_format(&head).is_some() => PanePathKind::Image,
            Ok(head) if looks_like_text(&head) => PanePathKind::File,
            _ => PanePathKind::Other,
        }
    };
    Some((kind, safe_to_open(path)))
}

/// The first reading of the text at byte `at` that exists on disk. This stats files, so it
/// must not run on a UI loop.
pub(crate) fn find(
    text: &str,
    at: usize,
    cwd: Option<&Path>,
    home: Option<&Path>,
) -> Option<Found> {
    let hostname = crate::platform::hostname();
    candidates(text, at).into_iter().find_map(|candidate| {
        let path = expand(&candidate.path, cwd, home, hostname.as_deref())?;
        let (kind, openable) = classify(&path)?;
        Some(Found {
            path,
            line: candidate.line,
            column: candidate.column,
            kind,
            openable,
            range: candidate.range,
        })
    })
}

#[cfg(test)]
mod tests;
