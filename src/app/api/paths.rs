//! `pane.path.resolve` and `pane.path.open` (ADR 0017).
//!
//! Resolving reads the pointed line on the app loop and looks files up off it: a stat on a
//! dead network mount must never stall the server.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::responses::{encode_error, encode_success};
use crate::api::schema::{
    Method, PaneLinkActivateParams, PaneLinkRegion, PanePathOpenParams, PanePathTarget, Request,
    ResponseResult,
};
use crate::app::App;
use crate::popup_size::PopupSize;

/// How long a lookup may take before the answer is "no path".
const LOOKUP_DEADLINE: Duration = Duration::from_secs(2);
/// Lookups that may be stuck at once; further ones are answered without trying.
const MAX_LOOKUPS: usize = 4;
static LOOKUPS: AtomicUsize = AtomicUsize::new(0);

/// What the lookup needs from the pane, copied out so it can run on its own thread.
pub(crate) struct PathLookup {
    cells: Vec<crate::ghostty::LineCell>,
    clicked: usize,
    cwd: Option<PathBuf>,
    home: Option<PathBuf>,
}

fn nothing() -> ResponseResult {
    ResponseResult::PanePathResolved {
        regions: Vec::new(),
        target: None,
    }
}

/// The viewport cells of `cells`, one region a row.
fn regions_of<'a>(
    cells: impl Iterator<Item = &'a crate::ghostty::LineCell>,
) -> Vec<PaneLinkRegion> {
    let mut regions: Vec<PaneLinkRegion> = Vec::new();
    for cell in cells {
        let Some(row) = cell.row else {
            continue;
        };
        let end = cell.col + cell.width.saturating_sub(1);
        match regions.last_mut().filter(|region| region.row == row) {
            Some(region) => region.end_col = end,
            None => regions.push(PaneLinkRegion {
                row,
                start_col: cell.col,
                end_col: end,
            }),
        }
    }
    regions
}

fn resolved(found: crate::path_open::Found, regions: Vec<PaneLinkRegion>) -> ResponseResult {
    let Some(path) = found.path.to_str() else {
        return nothing();
    };
    ResponseResult::PanePathResolved {
        regions,
        target: Some(PanePathTarget {
            path: path.to_owned(),
            line: found.line,
            column: found.column,
            kind: found.kind,
            openable: found.openable,
        }),
    }
}

impl PathLookup {
    /// An OSC 8 hyperlink on the pointed cell: only a `file://` one is a path.
    fn run_hyperlink(&self, uri: &str) -> ResponseResult {
        let hostname = crate::platform::hostname();
        let Some(path) = crate::path_open::expand(uri, None, None, hostname.as_deref())
            .filter(|_| uri.starts_with("file://"))
        else {
            return nothing();
        };
        let Some((kind, openable)) = crate::path_open::classify(&path) else {
            return nothing();
        };
        let same = |cell: &&crate::ghostty::LineCell| cell.uri.as_deref() == Some(uri);
        let start = self.cells[..self.clicked]
            .iter()
            .rposition(|cell| !same(&cell))
            .map_or(0, |index| index + 1);
        let regions = regions_of(self.cells[start..].iter().take_while(same));
        resolved(
            crate::path_open::Found {
                path,
                line: None,
                column: None,
                kind,
                openable,
                range: 0..0,
            },
            regions,
        )
    }

    /// Looks the pointed text up on disk. Blocks as long as the filesystem does.
    pub(crate) fn run(&self) -> ResponseResult {
        if let Some(uri) = self.cells[self.clicked].uri.as_deref() {
            return self.run_hyperlink(uri);
        }
        let text: String = self.cells.iter().map(|cell| cell.text.as_str()).collect();
        let at = self.cells[..self.clicked]
            .iter()
            .map(|cell| cell.text.len())
            .sum();
        let Some(found) =
            crate::path_open::find(&text, at, self.cwd.as_deref(), self.home.as_deref())
        else {
            return nothing();
        };
        let mut byte = 0;
        let covered = self.cells.iter().filter(|cell| {
            let start = byte;
            byte += cell.text.len();
            found.range.contains(&start)
        });
        let regions = regions_of(covered);
        resolved(found, regions)
    }
}

fn home_dir() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name)
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

impl App {
    fn path_lookup(
        &self,
        id: &str,
        params: &PaneLinkActivateParams,
    ) -> Result<Option<PathLookup>, String> {
        let (pane_id, line) =
            self.read_checked_pane_link(id, params, "path lookup", |runtime, col, row| {
                runtime.logical_line_at(col, row)
            })?;
        let Some((cells, clicked)) = line else {
            return Ok(None);
        };
        if clicked >= cells.len() || cells[clicked].text.trim().is_empty() {
            return Ok(None);
        }
        let cwd = self
            .state
            .active
            .into_iter()
            .chain(0..self.state.workspaces.len())
            .find_map(|ws_idx| {
                let workspace = self.state.workspaces.get(ws_idx)?;
                let tab = workspace
                    .tabs
                    .get(workspace.find_tab_index_for_pane(pane_id)?)?;
                tab.foreground_cwd_for_pane(pane_id, &self.terminal_runtimes)
                    .or_else(|| {
                        tab.cwd_for_pane(pane_id, &self.state.terminals, &self.terminal_runtimes)
                    })
            });
        Ok(Some(PathLookup {
            cells,
            clicked,
            cwd,
            home: home_dir(),
        }))
    }

    pub(super) fn handle_pane_path_resolve(
        &mut self,
        id: String,
        params: PaneLinkActivateParams,
    ) -> String {
        match self.path_lookup(&id, &params) {
            Ok(lookup) => encode_success(id, lookup.map_or_else(nothing, |lookup| lookup.run())),
            Err(error) => error,
        }
    }

    /// The server's form of `pane.path.resolve`: the lookup runs on its own thread and the
    /// reply goes to `respond_to`, within a deadline.
    pub(crate) fn handle_deferred_path_resolve(
        &self,
        request: Request,
        respond_to: mpsc::Sender<String>,
    ) {
        let Method::PanePathResolve(params) = request.method else {
            return;
        };
        let id = request.id;
        let lookup = match self.path_lookup(&id, &params) {
            Ok(Some(lookup)) if LOOKUPS.load(Ordering::Acquire) < MAX_LOOKUPS => lookup,
            Ok(_) => {
                let _ = respond_to.send(encode_success(id, nothing()));
                return;
            }
            Err(error) => {
                let _ = respond_to.send(error);
                return;
            }
        };
        LOOKUPS.fetch_add(1, Ordering::AcqRel);
        let failed = (respond_to.clone(), id.clone());
        let spawned = crate::thread_spawn::spawn_named("klark-path-lookup", move || {
            let (done, result) = mpsc::channel();
            let worker = crate::thread_spawn::spawn_named("klark-path-stat", move || {
                let _ = done.send(lookup.run());
                LOOKUPS.fetch_sub(1, Ordering::AcqRel);
            });
            if worker.is_err() {
                LOOKUPS.fetch_sub(1, Ordering::AcqRel);
            }
            let result = result
                .recv_timeout(LOOKUP_DEADLINE)
                .unwrap_or_else(|_| nothing());
            let _ = respond_to.send(encode_success(id, result));
        });
        if let Err(err) = spawned {
            LOOKUPS.fetch_sub(1, Ordering::AcqRel);
            let _ = failed.0.send(encode_error(
                failed.1,
                "server_unavailable",
                err.to_string(),
            ));
        }
    }

    /// Opens the preview popup. The preview process does all the filesystem work.
    pub(super) fn handle_pane_path_open(
        &mut self,
        id: String,
        params: PanePathOpenParams,
    ) -> String {
        if !Path::new(&params.path).is_absolute() || params.path.contains('\0') {
            return encode_error(id, "invalid_path", "an absolute path is required");
        }
        let klark = match std::env::current_exe() {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(err) => return encode_error(id, "preview_failed", err.to_string()),
        };
        let mut argv = vec![klark, "preview".to_owned()];
        if params.local {
            argv.push("--local".to_owned());
        }
        if let Some(line) = params.line {
            argv.extend(["--line".to_owned(), line.to_string()]);
        }
        argv.extend(["--".to_owned(), params.path]);
        let geometry = crate::app::popup::PopupGeometry {
            width: Some(PopupSize::Percent(85)),
            height: Some(PopupSize::Percent(85)),
        };
        match self.spawn_popup_argv_command(&argv, None, Vec::new(), geometry) {
            Ok(()) => encode_success(id, ResponseResult::Ok {}),
            Err(err) => encode_error(id, "preview_failed", err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
