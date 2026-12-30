use std::path::PathBuf;

use super::*;
use crate::api::schema::{PanePathKind, SuccessResponse};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("klark-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("docs")).unwrap();
        std::fs::write(path.join("docs/a long file name.md"), "# a\n").unwrap();
        std::fs::write(path.join("main.rs"), "fn main() {}\n").unwrap();
        // macOS temporary directories are behind a symlink; compare as written.
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An app with one pane of `cols` columns in `cwd`, showing `output`.
fn app_showing(cwd: &std::path::Path, cols: u16, output: &[u8]) -> (App, String) {
    let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(
        &crate::config::Config::default(),
        crate::app::AppPolicy::TEST,
        None,
        api_rx,
        crate::api::EventHub::default(),
    );
    app.state.workspaces = vec![crate::workspace::Workspace::test_new("paths")];
    app.state.ensure_test_terminals();
    app.state.active = Some(0);
    let pane_id = app.state.workspaces[0].tabs[0].root_pane;
    let public_id = app.public_pane_id(0, pane_id).unwrap();
    let terminal_id = app.state.workspaces[0].tabs[0].panes[&pane_id]
        .attached_terminal_id
        .clone();
    app.state.terminals.get_mut(&terminal_id).unwrap().cwd = cwd.to_path_buf();
    let (runtime, _rx) = crate::terminal::TerminalRuntime::test_with_channel(cols, 6);
    runtime.test_process_pty_bytes(output);
    app.terminal_runtimes.insert(terminal_id, runtime);
    (app, public_id)
}

fn params(pane_id: &str, col: u16, row: u16) -> PaneLinkActivateParams {
    PaneLinkActivateParams {
        pane_id: pane_id.to_owned(),
        viewport_row: row,
        col,
        content_revision: None,
        offset_from_bottom: None,
    }
}

fn resolved_of(response: &str) -> (Vec<PaneLinkRegion>, Option<PanePathTarget>) {
    let response: SuccessResponse = serde_json::from_str(response).unwrap();
    match response.result {
        ResponseResult::PanePathResolved { regions, target } => (regions, target),
        other => panic!("{other:?}"),
    }
}

fn resolve(
    app: &mut App,
    pane: &str,
    col: u16,
    row: u16,
) -> (Vec<PaneLinkRegion>, Option<PanePathTarget>) {
    resolved_of(&app.handle_api_request(Request {
        id: "path".into(),
        method: Method::PanePathResolve(params(pane, col, row)),
    }))
}

fn cells(regions: &[PaneLinkRegion]) -> Vec<(u16, u16, u16)> {
    regions
        .iter()
        .map(|region| (region.row, region.start_col, region.end_col))
        .collect()
}

#[tokio::test]
async fn a_relative_path_with_a_line_resolves_against_the_pane_directory() {
    let dir = Dir::new("relative");
    let (mut app, pane) = app_showing(&dir.0, 60, b"error in main.rs:12:5 here");
    let (regions, target) = resolve(&mut app, &pane, 10, 0);
    let target = target.expect("a path");
    assert_eq!(PathBuf::from(&target.path), dir.0.join("main.rs"));
    assert_eq!((target.line, target.column), (Some(12), Some(5)));
    assert_eq!(target.kind, PanePathKind::File);
    assert_eq!(cells(&regions), [(0, 9, 20)]);
    assert_eq!(resolve(&mut app, &pane, 1, 0), (Vec::new(), None));
}

#[tokio::test]
async fn a_quoted_path_wrapped_over_rows_resolves_from_either_row() {
    let dir = Dir::new("wrapped");
    let (mut app, pane) = app_showing(&dir.0, 20, b"see 'docs/a long file name.md' now");
    for (col, row) in [(8, 0), (3, 1)] {
        let (regions, target) = resolve(&mut app, &pane, col, row);
        let target = target.unwrap_or_else(|| panic!("row {row}"));
        assert!(
            target.path.ends_with("a long file name.md"),
            "{}",
            target.path
        );
        assert_eq!(cells(&regions), [(0, 5, 19), (1, 0, 8)]);
    }
}

#[tokio::test]
async fn a_path_that_does_not_exist_resolves_to_nothing() {
    let dir = Dir::new("missing");
    let (mut app, pane) = app_showing(&dir.0, 60, b"see nothing/here.rs:3 now");
    assert_eq!(resolve(&mut app, &pane, 8, 0), (Vec::new(), None));
}

#[tokio::test]
async fn an_osc8_file_link_is_a_path_and_a_web_link_is_not() {
    let dir = Dir::new("osc8");
    let file = dir.0.join("main.rs");
    let output = format!(
        "\x1b]8;;file://{}\x1b\\entry\x1b]8;;\x1b\\ \x1b]8;;https://example.com\x1b\\main.rs\x1b]8;;\x1b\\",
        file.display()
    );
    let (mut app, pane) = app_showing(&dir.0, 60, output.as_bytes());
    let (regions, target) = resolve(&mut app, &pane, 2, 0);
    assert_eq!(PathBuf::from(target.expect("file link").path), file);
    assert_eq!(cells(&regions), [(0, 0, 4)]);
    assert_eq!(resolve(&mut app, &pane, 8, 0), (Vec::new(), None));
}

#[tokio::test]
async fn the_servers_lookup_replies_from_its_own_thread() {
    let dir = Dir::new("deferred");
    let (app, pane) = app_showing(&dir.0, 60, b"main.rs");
    let (respond_to, response) = mpsc::channel();
    app.handle_deferred_path_resolve(
        Request {
            id: "path".into(),
            method: Method::PanePathResolve(params(&pane, 1, 0)),
        },
        respond_to,
    );
    let response = response.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(resolved_of(&response).1.is_some());
}

#[tokio::test]
async fn opening_needs_an_absolute_path() {
    let dir = Dir::new("open");
    let (mut app, _) = app_showing(&dir.0, 60, b"x");
    let response = app.handle_api_request(Request {
        id: "open".into(),
        method: Method::PanePathOpen(PanePathOpenParams {
            path: "main.rs".into(),
            line: None,
            column: None,
            local: true,
        }),
    });
    assert!(response.contains("invalid_path"), "{response}");
    assert!(app.state.popup_pane.is_none());
}
