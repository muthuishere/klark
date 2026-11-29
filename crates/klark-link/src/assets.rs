//! Assets from the hub to a pane (ADR 0011 B, person to agent).
//!
//! The hub sends `fetch_asset`; the machine downloads the bytes with its
//! machine token, stores them under `<data dir>/uploads/<sha8>-<name>`
//! (directory 0700, file 0600, swept after 24 h), checks the sha256 and size,
//! and prompts the pane with the absolute path.
//!
//! `KLARK_UPLOAD_DIR` moves the uploads elsewhere (see [`Custom`]).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

/// Files in the uploads dir older than this are deleted on every fetch.
pub const UPLOAD_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Hard cap on a single download (the hub caps people's uploads at 20 MB).
pub const MAX_FETCH: u64 = 100 * 1024 * 1024;
/// Whole fetch (download + prompt) must finish within this.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(120);

static PART: AtomicU64 = AtomicU64::new(0);

/// File extension for a mime type; unknown types get `bin`.
pub fn ext_for_mime(mime: Option<&str>) -> &'static str {
    let m = mime
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match m.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/heic" => "heic",
        "image/heif" => "heif",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/markdown" => "md",
        "text/csv" => "csv",
        "application/json" => "json",
        "application/zip" => "zip",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/yaml" | "application/x-yaml" | "text/yaml" | "text/x-yaml" => "yaml",
        "text/x-log" => "log",
        _ => "bin",
    }
}

/// Longest stored file name (after the `<sha8>-` prefix).
const MAX_NAME: usize = 80;

/// The file name kept in the stored path: basename only, `[A-Za-z0-9._-]`,
/// at most 80 chars (the extension survives the cut). `None` when nothing
/// usable is left, so the caller falls back to `<sha8>.<ext>`.
pub fn sanitize_name(name: &str, mime: Option<&str>) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut n: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    n = n.trim_start_matches('.').to_string();
    if n.chars().all(|c| c == '_' || c == '.') {
        return None;
    }
    let ext = ext_for_mime(mime);
    if !n.contains('.') && ext != "bin" {
        n = format!("{n}.{ext}");
    }
    if n.len() > MAX_NAME {
        n = match n.rfind('.').filter(|&i| n.len() - i <= 16) {
            Some(i) => format!("{}{}", &n[..MAX_NAME - (n.len() - i)], &n[i..]),
            None => n[..MAX_NAME].to_string(),
        };
    }
    Some(n)
}

pub fn valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Create the uploads dir (0700, and tighten it if it already exists).
pub fn prepare_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(())
}

/// Delete regular files in `dir` last modified more than `ttl` ago.
pub fn sweep(dir: &Path, ttl: Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let now = SystemTime::now();
    let mut removed = 0;
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let old = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age > ttl);
        if old && std::fs::remove_file(e.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// A writer that hashes and counts what passes through, and gives up after
/// a deadline so a stalled hub cannot hold the fetch forever.
struct HashingWriter<W: Write> {
    inner: W,
    hasher: Sha256,
    deadline: Instant,
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if Instant::now() > self.deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "fetch timed out",
            ));
        }
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Store bytes produced by `fill` as `<dir>/<sha8>-<name>` (`<sha8>.<ext>` when
/// there is no usable name), verifying the
/// sha256 and size. Writes to a 0600 `create_new` temp file first and renames
/// it into place, so a half-written or wrong file never carries the final name.
pub fn store<F>(
    dir: &Path,
    sha256: &str,
    size: u64,
    mime: Option<&str>,
    name: Option<&str>,
    fill: F,
) -> Result<PathBuf, String>
where
    F: FnOnce(&mut dyn Write) -> Result<u64, String>,
{
    store_in(dir, None, sha256, size, mime, name, fill)
}

/// [`store`] for either layout: with `custom`, the file keeps its sanitised
/// name (a clash with different bytes gets `-<4 hex>` before the extension)
/// and the dir is swept by the custom retention rules, not the 24 h one.
pub fn store_in<F>(
    dir: &Path,
    custom: Option<&Custom>,
    sha256: &str,
    size: u64,
    mime: Option<&str>,
    name: Option<&str>,
    fill: F,
) -> Result<PathBuf, String>
where
    F: FnOnce(&mut dyn Write) -> Result<u64, String>,
{
    if !valid_sha256(sha256) {
        return Err(format!("bad sha256: {sha256}"));
    }
    if size > MAX_FETCH {
        return Err(format!("asset of {size} bytes exceeds {MAX_FETCH}"));
    }
    let sha = sha256.to_ascii_lowercase();
    let clean = name.and_then(|n| sanitize_name(n, mime));
    let dest = match custom {
        None => {
            prepare_dir(dir)?;
            sweep(dir, UPLOAD_TTL);
            dir.join(match clean {
                Some(n) => format!("{}-{n}", &sha[..8]),
                None => format!("{}.{}", &sha[..8], ext_for_mime(mime)),
            })
        }
        Some(c) => {
            c.sweep();
            create_private_dirs(dir)?;
            let base = clean.unwrap_or_else(|| format!("{}.{}", &sha[..8], ext_for_mime(mime)));
            pick_free(dir, &base, &sha)
        }
    };
    if dest.exists() && file_sha256(&dest).as_deref() == Ok(sha.as_str()) {
        return Ok(dest);
    }
    let part = dir.join(format!(
        ".{sha}.part-{}-{}",
        std::process::id(),
        PART.fetch_add(1, Ordering::Relaxed)
    ));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts
        .open(&part)
        .map_err(|e| format!("{}: {e}", part.display()))?;
    let mut w = HashingWriter {
        inner: std::io::BufWriter::new(file),
        hasher: Sha256::new(),
        deadline: Instant::now() + FETCH_TIMEOUT,
    };
    let outcome = fill(&mut w).and_then(|n| {
        w.flush().map_err(|e| e.to_string())?;
        let got = hex(&w.hasher.clone().finalize());
        if n != size {
            Err(format!("size mismatch: expected {size}, got {n}"))
        } else if got != sha {
            Err(format!("sha256 mismatch: expected {sha}, got {got}"))
        } else {
            Ok(())
        }
    });
    drop(w);
    if let Err(e) = outcome {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("{}: {e}", dest.display())
    })?;
    Ok(dest)
}

/// Create `dir` and any missing parents with mode 0700 (existing dirs are left as they are).
fn create_private_dirs(dir: &Path) -> Result<(), String> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// `name` if free (or already holding these bytes), else `stem-<4 hex of the sha>.ext`,
/// moving along the sha if that clashes too.
fn pick_free(dir: &Path, name: &str, sha: &str) -> PathBuf {
    let same = |p: &Path| !p.exists() || file_sha256(p).as_deref() == Ok(sha);
    let first = dir.join(name);
    if same(&first) {
        return first;
    }
    let (stem, ext) = match name.rfind('.').filter(|&i| i > 0) {
        Some(i) => (&name[..i], &name[i..]),
        None => (name, ""),
    };
    for i in 0..sha.len() / 4 {
        let p = dir.join(format!("{stem}-{}{ext}", &sha[i * 4..i * 4 + 4]));
        if same(&p) {
            return p;
        }
    }
    dir.join(format!("{stem}-{sha}{ext}"))
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// Today's local date as (year, month, day).
fn local_ymd() -> (i64, i64, i64) {
    #[cfg(unix)]
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if !libc::localtime_r(&t, &mut tm).is_null() {
            return (
                tm.tm_year as i64 + 1900,
                tm.tm_mon as i64 + 1,
                tm.tm_mday as i64,
            );
        }
    }
    let days = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86400)
        .unwrap_or(0) as i64;
    // civil from days (UTC fallback)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `YYYY-MM-DD` -> days since the epoch, `None` for anything else.
fn parse_ymd(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| {
        let t = s.get(r)?;
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse::<i64>().ok())
            .flatten()
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from_civil(y, m, d))
}

/// Default retention of a `KLARK_UPLOAD_DIR` folder, in days.
pub const CUSTOM_KEEP_DAYS: u64 = 2;

/// Where uploads go when `KLARK_UPLOAD_DIR` is set: the template with `~` and
/// `{date}` (YYYY-MM-DD, local time) expanded. Files keep their own name and
/// the folder is swept after `KLARK_UPLOAD_KEEP_DAYS` (default 2): dated
/// sibling folders older than that when the template has `{date}`, else files
/// older than that in the folder. Nothing else is ever touched.
#[derive(Debug, Clone, PartialEq)]
pub struct Custom {
    /// The folder to write into.
    pub dir: PathBuf,
    keep_days: u64,
    /// `(parent, prefix, suffix)` of the dated folder name when the template has `{date}`.
    dated: Option<(PathBuf, String, String)>,
    today: i64,
}

impl Custom {
    /// From the environment; `None` when `KLARK_UPLOAD_DIR` is unset or empty.
    pub fn from_env() -> Option<Self> {
        let dir = std::env::var("KLARK_UPLOAD_DIR").ok()?;
        let keep = std::env::var("KLARK_UPLOAD_KEEP_DAYS").ok();
        let home = std::env::var("HOME").ok();
        Self::new(&dir, keep.as_deref(), home.as_deref(), local_ymd())
    }

    pub fn new(
        template: &str,
        keep_days: Option<&str>,
        home: Option<&str>,
        ymd: (i64, i64, i64),
    ) -> Option<Self> {
        let template = template.trim();
        if template.is_empty() {
            return None;
        }
        let date = format!("{:04}-{:02}-{:02}", ymd.0, ymd.1, ymd.2);
        let expanded = match (template, home) {
            ("~", Some(h)) => h.to_string(),
            (t, Some(h)) if t.starts_with("~/") => {
                format!("{}/{}", h.trim_end_matches('/'), &t[2..])
            }
            (t, _) => t.to_string(),
        };
        let keep_days = keep_days
            .and_then(|k| k.trim().parse().ok())
            .unwrap_or(CUSTOM_KEEP_DAYS);
        let path = PathBuf::from(&expanded);
        let comps: Vec<_> = path.components().collect();
        let dated = comps
            .iter()
            .position(|c| c.as_os_str().to_string_lossy().contains("{date}"))
            .map(|i| {
                let comp = comps[i].as_os_str().to_string_lossy().to_string();
                let (pre, suf) = comp.split_once("{date}").unwrap();
                let parent: PathBuf = comps[..i].iter().collect();
                (parent, pre.to_string(), suf.replace("{date}", &date))
            });
        Some(Custom {
            dir: PathBuf::from(expanded.replace("{date}", &date)),
            keep_days,
            dated,
            today: days_from_civil(ymd.0, ymd.1, ymd.2),
        })
    }

    /// Apply the retention rules; returns how many entries were removed.
    pub fn sweep(&self) -> usize {
        let Some((parent, prefix, suffix)) = &self.dated else {
            return sweep(&self.dir, Duration::from_secs(self.keep_days * 86400));
        };
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let Ok(entries) = std::fs::read_dir(parent) else {
            return 0;
        };
        let mut removed = 0;
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(date) = name
                .strip_prefix(prefix.as_str())
                .and_then(|n| n.strip_suffix(suffix.as_str()))
            else {
                continue;
            };
            let Some(day) = parse_ymd(date) else { continue };
            let is_real_dir = e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink());
            if is_real_dir
                && self.today - day > self.keep_days as i64
                && std::fs::remove_dir_all(e.path()).is_ok()
            {
                removed += 1;
            }
        }
        removed
    }
}

/// Download `<hub>/api/assets/<sha256>` with the machine token into the
/// uploads dir. Returns the stored file's absolute path.
pub fn fetch(
    hub_base: &str,
    token: &str,
    dir: &Path,
    sha256: &str,
    size: u64,
    mime: Option<&str>,
    name: Option<&str>,
) -> Result<PathBuf, String> {
    let url = format!("{hub_base}/api/assets/{}", sha256.to_ascii_lowercase());
    let custom = Custom::from_env();
    let dir = custom.as_ref().map_or(dir, |c| c.dir.as_path());
    store_in(dir, custom.as_ref(), sha256, size, mime, name, |w| {
        crate::http::get_to_writer(&url, Some(token), w, size, Duration::from_secs(30))
    })
}

/// The text the pane's agent is prompted with.
pub fn prompt_text(name: Option<&str>, path: &Path, caption: Option<&str>) -> String {
    let from = name.filter(|n| !n.trim().is_empty()).unwrap_or("hub");
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some(
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "heif" | "avif" | "bmp" | "tiff",
        ) => "image",
        _ => "file",
    };
    let mut text = format!("[{kind} from {from}] {}", path.display());
    if let Some(c) = caption.map(str::trim).filter(|c| !c.is_empty()) {
        text.push('\n');
        text.push_str(c);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "klark-assets-{tag}-{}-{}",
            std::process::id(),
            PART.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn sha(data: &[u8]) -> String {
        hex(&Sha256::digest(data))
    }

    #[cfg(unix)]
    #[test]
    fn stores_with_private_perms() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tmp("perm").join("uploads");
        let data = b"\x89PNG fake";
        let p = store(
            &dir,
            &sha(data),
            data.len() as u64,
            Some("image/png"),
            Some("shot.png"),
            |w| {
                w.write_all(data).unwrap();
                Ok(data.len() as u64)
            },
        )
        .unwrap();
        assert_eq!(p, dir.join(format!("{}-shot.png", &sha(data)[..8])));
        assert_eq!(std::fs::read(&p).unwrap(), data);
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&p), 0o600);
        assert_eq!(mode(&dir), 0o700);
        // Same asset again is reused, not rewritten.
        let again = store(
            &dir,
            &sha(data),
            data.len() as u64,
            Some("image/png"),
            Some("shot.png"),
            |_| panic!("should not download twice"),
        )
        .unwrap();
        assert_eq!(again, p);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn sha_or_size_mismatch_is_rejected_and_leaves_nothing() {
        let dir = tmp("bad");
        let good = sha(b"expected");
        let e = store(&dir, &good, 8, None, None, |w| {
            w.write_all(b"tampered").unwrap();
            Ok(8)
        })
        .unwrap_err();
        assert!(e.contains("sha256 mismatch"), "{e}");
        let e = store(&dir, &good, 9, None, None, |w| {
            w.write_all(b"expected").unwrap();
            Ok(8)
        })
        .unwrap_err();
        assert!(e.contains("size mismatch"), "{e}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        assert!(store(&dir, "../etc/passwd", 1, None, None, |_| Ok(1)).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sweep_removes_only_old_files() {
        let dir = tmp("sweep");
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.png");
        let new = dir.join("new.png");
        std::fs::write(&old, b"o").unwrap();
        std::fs::write(&new, b"n").unwrap();
        let f = std::fs::File::options().write(true).open(&old).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(25 * 3600))
            .unwrap();
        drop(f);
        assert_eq!(sweep(&dir, UPLOAD_TTL), 1);
        assert!(!old.exists() && new.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn put(dir: &Path, c: &Custom, data: &[u8], name: &str) -> PathBuf {
        store_in(
            dir,
            Some(c),
            &sha(data),
            data.len() as u64,
            None,
            Some(name),
            |w| {
                w.write_all(data).unwrap();
                Ok(data.len() as u64)
            },
        )
        .unwrap()
    }

    #[test]
    fn custom_dir_placeholders() {
        let c = Custom::new("~/up/{date}", None, Some("/home/me"), (2026, 11, 29)).unwrap();
        assert_eq!(c.dir, PathBuf::from("/home/me/up/2026-11-29"));
        let c = Custom::new("/x/y", Some("5"), Some("/home/me"), (2026, 1, 2)).unwrap();
        assert_eq!((c.dir, c.keep_days), (PathBuf::from("/x/y"), 5));
        assert!(Custom::new("  ", None, None, (2026, 1, 2)).is_none());
        assert_eq!(
            Custom::new("/x", Some("junk"), None, (2026, 1, 2))
                .unwrap()
                .keep_days,
            2
        );
    }

    #[cfg(unix)]
    #[test]
    fn custom_dir_keeps_name_suffixes_clashes_and_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let root = tmp("custom");
        let c = Custom::new(
            &format!("{}/up/{{date}}", root.display()),
            None,
            None,
            (2026, 11, 29),
        )
        .unwrap();
        let a = put(&c.dir, &c, b"one", "report.docx");
        assert_eq!(a, c.dir.join("report.docx"));
        // Same bytes again: reused. Different bytes, same name: -<4 hex> before the extension.
        assert_eq!(put(&c.dir, &c, b"one", "report.docx"), a);
        let b = put(&c.dir, &c, b"two", "report.docx");
        let want = format!("report-{}.docx", &sha(b"two")[..4]);
        assert_eq!(b, c.dir.join(want));
        assert_eq!(std::fs::read(&a).unwrap(), b"one");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&a), 0o600);
        assert_eq!(mode(&c.dir), 0o700);
        assert_eq!(mode(c.dir.parent().unwrap()), 0o700);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn custom_sweep_removes_only_old_dated_folders() {
        let root = tmp("csweep");
        let parent = root.join("up");
        for n in [
            "2026-11-25",
            "2026-11-26",
            "2026-11-27",
            "2026-11-29",
            "notes",
            "2026-11-2",
            "2026-13-01x",
        ] {
            std::fs::create_dir_all(parent.join(n)).unwrap();
            std::fs::write(parent.join(n).join("f.txt"), b"x").unwrap();
        }
        std::fs::write(parent.join("2026-01-01"), b"a file, not a folder").unwrap();
        let c = Custom::new(
            &format!("{}/{{date}}", parent.display()),
            None,
            None,
            (2026, 11, 29),
        )
        .unwrap();
        assert_eq!(c.sweep(), 2); // 25th and 26th are more than 2 days old
        let left: std::collections::BTreeSet<_> = std::fs::read_dir(&parent)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        let want: std::collections::BTreeSet<_> = [
            "2026-01-01",
            "2026-11-27",
            "2026-11-29",
            "notes",
            "2026-11-2",
            "2026-13-01x",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(left, want);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn custom_sweep_without_date_removes_old_files_in_the_dir() {
        let root = tmp("cflat");
        std::fs::create_dir_all(&root).unwrap();
        let (old, new) = (root.join("old.txt"), root.join("new.txt"));
        std::fs::write(&old, b"o").unwrap();
        std::fs::write(&new, b"n").unwrap();
        let f = std::fs::File::options().write(true).open(&old).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(3 * 86400))
            .unwrap();
        drop(f);
        let c = Custom::new(&root.display().to_string(), Some("2"), None, local_ymd()).unwrap();
        assert_eq!(c.sweep(), 1);
        assert!(!old.exists() && new.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn date_helpers() {
        assert_eq!(parse_ymd("1970-01-02"), Some(1));
        assert_eq!(parse_ymd("2026-11-29"), Some(days_from_civil(2026, 11, 29)));
        assert_eq!(parse_ymd("2026-11-2"), None);
        assert_eq!(parse_ymd("2026-13-01"), None);
        let (y, m, d) = local_ymd();
        assert!(y >= 2026 && (1..=12).contains(&m) && (1..=31).contains(&d));
    }

    #[test]
    fn document_mimes() {
        let ox = "application/vnd.openxmlformats-officedocument";
        assert_eq!(ext_for_mime(Some("application/pdf")), "pdf");
        assert_eq!(
            ext_for_mime(Some(&format!("{ox}.wordprocessingml.document"))),
            "docx"
        );
        assert_eq!(
            ext_for_mime(Some(&format!("{ox}.spreadsheetml.sheet"))),
            "xlsx"
        );
        assert_eq!(
            ext_for_mime(Some(&format!("{ox}.presentationml.presentation"))),
            "pptx"
        );
        assert_eq!(ext_for_mime(Some("application/zip")), "zip");
        assert_eq!(ext_for_mime(Some("text/plain; charset=utf-8")), "txt");
        assert_eq!(ext_for_mime(Some("text/markdown")), "md");
        assert_eq!(ext_for_mime(Some("text/csv")), "csv");
        assert_eq!(ext_for_mime(Some("application/json")), "json");
        assert_eq!(ext_for_mime(Some("application/yaml")), "yaml");
    }

    #[test]
    fn names_are_sanitised() {
        let m = Some("application/pdf");
        assert_eq!(
            sanitize_name("report.pdf", m).as_deref(),
            Some("report.pdf")
        );
        assert_eq!(
            sanitize_name("../../etc/pa ss\\my file (1).pdf", m).as_deref(),
            Some("my_file__1_.pdf")
        );
        assert_eq!(sanitize_name("notes", m).as_deref(), Some("notes.pdf"));
        assert_eq!(sanitize_name("notes", None).as_deref(), Some("notes"));
        assert_eq!(
            sanitize_name(".hidden.txt", None).as_deref(),
            Some("hidden.txt")
        );
        assert_eq!(sanitize_name("", m), None);
        assert_eq!(sanitize_name("///", m), None);
        assert_eq!(sanitize_name("日本語", None), None);
        let long = format!("{}.pdf", "a".repeat(200));
        let n = sanitize_name(&long, m).unwrap();
        assert_eq!(n.len(), 80);
        assert!(n.ends_with(".pdf"));
    }

    #[test]
    fn stored_name_and_fallback() {
        let dir = tmp("name");
        let data = b"%PDF-1.7";
        let put = |name: Option<&str>| {
            store(&dir, &sha(data), 8, Some("application/pdf"), name, |w| {
                w.write_all(data).unwrap();
                Ok(8)
            })
            .unwrap()
        };
        let s8 = &sha(data)[..8];
        assert_eq!(
            put(Some("../q3 report.pdf")),
            dir.join(format!("{s8}-q3_report.pdf"))
        );
        assert_eq!(put(None), dir.join(format!("{s8}.pdf")));
        assert_eq!(put(Some("")), dir.join(format!("{s8}.pdf")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mime_and_prompt() {
        assert_eq!(ext_for_mime(Some("image/jpeg")), "jpg");
        assert_eq!(ext_for_mime(Some("text/html")), "bin");
        assert_eq!(ext_for_mime(None), "bin");
        let p = Path::new("/d/uploads/ab.png");
        assert_eq!(
            prompt_text(None, p, None),
            "[image from hub] /d/uploads/ab.png"
        );
        assert_eq!(
            prompt_text(None, Path::new("/d/uploads/ab-r.pdf"), None),
            "[file from hub] /d/uploads/ab-r.pdf"
        );
        assert_eq!(
            prompt_text(Some("anna"), p, Some("what is this?")),
            "[image from anna] /d/uploads/ab.png\nwhat is this?"
        );
    }

    #[test]
    fn fetch_streams_from_a_local_hub() {
        use std::io::{Read, Write as _};
        use std::net::TcpListener;
        let data = vec![7u8; 300_000];
        let digest = sha(&data);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = data.clone();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            s.write_all(&body).unwrap();
            req
        });
        let dir = tmp("fetch");
        let p = fetch(
            &format!("http://127.0.0.1:{port}"),
            "mtok",
            &dir,
            &digest,
            data.len() as u64,
            Some("image/png"),
            Some("a b.png"),
        )
        .unwrap();
        assert!(p
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with("-a_b.png"));
        let req = server.join().unwrap();
        assert!(
            req.starts_with(&format!("GET /api/assets/{digest} HTTP/1.1\r\n")),
            "{req}"
        );
        assert!(req.contains("Authorization: Bearer mtok\r\n"));
        assert_eq!(std::fs::read(p).unwrap(), data);
        let _ = std::fs::remove_dir_all(dir);
    }
}
