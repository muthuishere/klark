//! `klark preview`: a read-only look at a file, run in the popup a clicked path opens
//! (ADR 0017). Nothing from the file reaches the terminal unfiltered.

mod load;
mod view;

use std::path::PathBuf;

const USAGE: &str = "klark preview: look at a file without opening an editor (ADR 0017)

usage:
  klark preview <path>[:line[:column]]        text, code, Markdown or an image
  klark preview --line <n> -- <path>          when the name itself ends in :<digits>

keys:
  arrows, j k, PgUp PgDn, space, g G, mouse wheel    scroll
  left right, h l                                    scroll sideways
  /text Enter, n, N                                  search
  r                 show in the file manager (with --local)
  o                 open with the default app (with --local; never for programs or scripts)
  q, Esc            close

options:
  --local           the person looking is on this machine: offer r and o
  --line <n>        start at this line

Files over 10 MB, images over 40 megapixels and files that look like credentials are not shown.
";

#[derive(Debug, PartialEq, Eq)]
struct Options {
    path: String,
    line: Option<u32>,
    local: bool,
}

fn parse(args: &[String]) -> Result<Option<Options>, String> {
    let (mut path, mut line, mut local, mut literal) = (None, None, false, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" if !literal => return Ok(None),
            "--local" if !literal => local = true,
            "--line" if !literal => {
                let value = args.next().ok_or("--line needs a number")?;
                line = Some(value.parse().map_err(|_| "--line needs a number")?);
            }
            "--" if !literal => literal = true,
            other if !literal && other.starts_with('-') => {
                return Err(format!("unknown option: {other}"));
            }
            other => {
                if path.replace((other.to_owned(), literal)).is_some() {
                    return Err("one path at a time".into());
                }
            }
        }
    }
    let Some((mut path, exact)) = path else {
        return Ok(None);
    };
    // A suffix is read only from a name given plainly that does not exist as typed.
    if !exact && !PathBuf::from(&path).exists() {
        let stripped = klark_link::files::strip_line_suffix(&path).to_owned();
        if stripped.len() < path.len() {
            let suffix = &path[stripped.len() + 1..];
            line = line.or_else(|| suffix.split(':').next().and_then(|n| n.parse().ok()));
            path = stripped;
        }
    }
    Ok(Some(Options { path, line, local }))
}

pub(crate) fn run(args: &[String]) -> ! {
    let options = match parse(args) {
        Ok(Some(options)) => options,
        Ok(None) => {
            print!("{USAGE}");
            std::process::exit(0);
        }
        Err(err) => {
            eprintln!("klark preview: {err}\n{USAGE}");
            std::process::exit(2);
        }
    };
    let cwd = std::env::current_dir().ok();
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let hostname = crate::platform::hostname();
    // A full path on the share this program already runs on (the popup of a pane there)
    // reaches no new host.
    let same_share = cfg!(windows)
        && cwd.as_deref().is_some_and(|cwd| {
            crate::path_open::on_the_same_share(&options.path, &cwd.to_string_lossy())
        });
    let found = if same_share {
        Some(PathBuf::from(&options.path))
    } else {
        crate::path_open::expand(
            &options.path,
            cwd.as_deref(),
            home.as_deref(),
            hostname.as_deref(),
        )
    };
    let Some(path) = found else {
        eprintln!("klark preview: cannot read that path");
        std::process::exit(1);
    };
    let kitty = crate::config::Config::load()
        .config
        .kitty_graphics_enabled();
    let document = load::load(&path, kitty);
    match view::show(&path, document, options.line, options.local) {
        Ok(()) => std::process::exit(0),
        Err(err) => {
            eprintln!("klark preview: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn a_line_suffix_is_read_unless_the_path_follows_the_separator() {
        let plain = parse(&args(&["missing.rs:12:5"])).unwrap().unwrap();
        assert_eq!((plain.path.as_str(), plain.line), ("missing.rs", Some(12)));
        let exact = parse(&args(&["--local", "--line", "3", "--", "-odd:4"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            (exact.path.as_str(), exact.line, exact.local),
            ("-odd:4", Some(3), true)
        );
        assert!(parse(&args(&["--nope"])).is_err());
        assert_eq!(parse(&args(&["--help"])), Ok(None));
    }
}
