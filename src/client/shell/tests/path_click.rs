use super::*;
use crate::api::schema::{Method, PanePathKind, PanePathTarget, ResponseResult};
use crate::config::PathClicksConfig;

const METHODS: [&str; 6] = [
    "pane.selection.read",
    "pane.link.resolve",
    "pane.link.activate",
    "pane.path.resolve",
    "pane.path.open",
    "tab.create",
];

/// A pane whose first row reads `text`.
fn path_surface(text: &str, mouse_reporting: bool) -> PaneSurfaceFrame {
    let mut surface = surface();
    let buffer = Buffer::with_lines([text, ""]);
    let width = buffer.area.width;
    surface.frame = FrameData::from_ratatui_buffer_with_hyperlinks(&buffer, None, &[]);
    let rect = SurfaceRect {
        x: 0,
        y: 0,
        width,
        height: 2,
    };
    surface.panes[0].rect = rect;
    surface.panes[0].inner_rect = rect;
    surface.panes[0].mouse_reporting = mouse_reporting;
    surface
}

fn state_with(methods: Option<&[&str]>, text: &str, mouse_reporting: bool) -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.config.client_on_this_machine = true;
    state.set_snapshot(Box::new(snapshot()));
    state.set_endpoint_methods(
        methods.map(|methods| methods.iter().map(|m| (*m).to_owned()).collect()),
    );
    state.set_pane_surface(path_surface(text, mouse_reporting));
    state.compose(106, 20).unwrap();
    state
}

fn state(text: &str) -> ClientShellState {
    state_with(Some(&METHODS), text, false)
}

fn mouse(state: &ClientShellState, kind: MouseEventKind, col: u16) -> MouseEvent {
    let pane = &state.hits.panes[0];
    MouseEvent {
        kind,
        column: pane.inner_rect.x + col,
        row: pane.inner_rect.y,
        modifiers: KeyModifiers::empty(),
    }
}

fn send(state: &mut ClientShellState, kind: MouseEventKind, col: u16) -> ClientShellInput {
    let event = mouse(state, kind, col);
    state.handle_raw_events(vec![RawInputEvent::Mouse(event)])
}

fn requests(outcome: &ClientShellInput) -> Vec<(String, Method)> {
    outcome
        .actions
        .iter()
        .filter_map(|action| match action {
            ClientShellAction::Endpoint { request, .. } => {
                Some((request.id.clone(), request.method.clone()))
            }
            _ => None,
        })
        .collect()
}

fn path_request(outcome: &ClientShellInput) -> Option<String> {
    requests(outcome)
        .into_iter()
        .find(|(_, method)| matches!(method, Method::PanePathResolve(_)))
        .map(|(id, _)| id)
}

fn click(state: &mut ClientShellState, col: u16) -> Option<String> {
    let down = send(state, MouseEventKind::Down(MouseButton::Left), col);
    assert_eq!(path_request(&down), None, "nothing is asked on the press");
    path_request(&send(state, MouseEventKind::Up(MouseButton::Left), col))
}

fn target(kind: PanePathKind, openable: bool) -> PanePathTarget {
    PanePathTarget {
        path: "/work/notes.md".into(),
        line: Some(3),
        column: None,
        kind,
        openable,
    }
}

/// Answers with the path in columns 4 to 11.
fn answer_now(
    state: &mut ClientShellState,
    id: &str,
    target: PanePathTarget,
) -> (bool, Vec<ClientShellAction>) {
    state.handle_endpoint_result(
        "boot-1",
        id,
        Ok(ResponseResult::PanePathResolved {
            regions: vec![crate::api::schema::PaneLinkRegion {
                row: 0,
                start_col: 4,
                end_col: 11,
            }],
            target: Some(target),
        }),
    )
}

/// Answers, then lets the double-click window pass.
fn answer(
    state: &mut ClientShellState,
    id: &str,
    target: PanePathTarget,
) -> (bool, Vec<ClientShellAction>) {
    let (repaint, mut actions) = answer_now(state, id, target);
    let later = state.tick_path_clicks(std::time::Instant::now() + DOUBLE_CLICK);
    actions.extend(later.actions);
    (repaint || later.repaint, actions)
}

fn method(actions: &[ClientShellAction]) -> Method {
    match actions {
        [ClientShellAction::Endpoint { request, .. }] => request.method.clone(),
        other => panic!("expected one request, got {other:?}"),
    }
}

const TEXT: &str = "see notes.md here";

const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(350);

#[test]
fn a_click_opens_on_release_in_a_preview() {
    let mut state = state(TEXT);
    let id = click(&mut state, 6).expect("release asks");
    let (_, actions) = answer(&mut state, &id, target(PanePathKind::File, true));
    let Method::PanePathOpen(params) = method(&actions) else {
        panic!("preview");
    };
    assert_eq!(params.path, "/work/notes.md");
    assert_eq!(params.line, Some(3));
    assert!(params.local);
}

#[test]
fn a_folder_opens_a_tab_in_the_workspace() {
    let mut state = state(TEXT);
    let id = click(&mut state, 6).unwrap();
    let (_, actions) = answer(&mut state, &id, target(PanePathKind::Dir, true));
    let Method::TabCreate(params) = method(&actions) else {
        panic!("tab");
    };
    assert_eq!(params.cwd.as_deref(), Some("/work/notes.md"));
    assert!(params.focus);
    assert!(params.workspace_id.is_some());
}

#[test]
fn system_mode_uses_the_default_app_only_locally_and_only_when_safe() {
    for (on_this_machine, openable, opened) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        let mut state = state(TEXT);
        state.config.path_clicks = PathClicksConfig::System;
        state.config.client_on_this_machine = on_this_machine;
        let id = click(&mut state, 6).unwrap();
        let (_, actions) = answer(&mut state, &id, target(PanePathKind::File, openable));
        if opened {
            assert!(matches!(&actions[..], [ClientShellAction::OpenPath(_)]));
        } else {
            assert!(
                matches!(method(&actions), Method::PanePathOpen(p) if p.local == on_this_machine)
            );
        }
    }
}

#[test]
fn a_drag_from_a_path_selects_and_opens_nothing() {
    let mut state = state(TEXT);
    send(&mut state, MouseEventKind::Down(MouseButton::Left), 5);
    send(&mut state, MouseEventKind::Drag(MouseButton::Left), 10);
    assert!(state.selection.is_some(), "the drag still selects");
    let up = send(&mut state, MouseEventKind::Up(MouseButton::Left), 10);
    assert_eq!(path_request(&up), None);
}

#[test]
fn a_newer_press_or_changed_cells_drop_the_click() {
    let mut pressed_again = state(TEXT);
    let id = click(&mut pressed_again, 6).unwrap();
    assert_eq!(
        click(&mut pressed_again, 6),
        None,
        "a double click asks once"
    );
    let (_, actions) = answer(&mut pressed_again, &id, target(PanePathKind::File, true));
    assert!(actions.is_empty());

    let mut changed = state(TEXT);
    let id = click(&mut changed, 6).unwrap();
    let mut next = path_surface("see other.rs here", false);
    next.surface_revision += 1;
    next.panes[0].content_revision += 2;
    changed.set_pane_surface(next);
    let (_, actions) = answer(&mut changed, &id, target(PanePathKind::File, true));
    assert!(actions.is_empty());
}

#[test]
fn nothing_is_asked_when_off_unsupported_or_the_app_reads_the_mouse() {
    let mut off = state(TEXT);
    off.config.path_clicks = PathClicksConfig::Off;
    assert_eq!(click(&mut off, 6), None);
    let older: [&str; 2] = ["pane.link.resolve", "pane.link.activate"];
    for methods in [Some(&older[..]), None] {
        let mut state = state_with(methods, TEXT, false);
        assert_eq!(click(&mut state, 6), None, "{methods:?}");
    }
    let mut app = state_with(Some(&METHODS), TEXT, true);
    assert_eq!(click(&mut app, 6), None);
    assert_eq!(click(&mut state(TEXT), 3), None, "a blank cell");
}

#[test]
fn a_web_link_click_is_unchanged() {
    let mut state = state("go https://example.com now");
    let down = send(&mut state, MouseEventKind::Down(MouseButton::Left), 8);
    assert!(matches!(
        &requests(&down)[..],
        [(_, Method::PaneLinkActivate(_))]
    ));
    let up = send(&mut state, MouseEventKind::Up(MouseButton::Left), 8);
    assert_eq!(path_request(&up), None);
}

#[test]
fn a_resting_pointer_underlines_a_path() {
    let mut state = state(TEXT);
    let moved = send(&mut state, MouseEventKind::Moved, 6);
    assert_eq!(path_request(&moved), None, "not before the pointer rests");
    let early = state.tick_path_clicks(std::time::Instant::now());
    assert_eq!(path_request(&early), None);
    // The web link lookup for the same cell has answered.
    state.pending_requests.clear();
    let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let id = path_request(&state.tick_path_clicks(later)).expect("rested");
    let (repaint, actions) = answer(&mut state, &id, target(PanePathKind::File, true));
    assert!(repaint && actions.is_empty());
    let frame = state.compose(106, 20).unwrap();
    let pane = &state.hits.panes[0];
    let underlined = |col: u16| {
        frame.cells[usize::from(pane.inner_rect.y) * usize::from(frame.width)
            + usize::from(pane.inner_rect.x + col)]
        .modifier
            & Modifier::UNDERLINED.bits()
            != 0
    };
    assert!(!underlined(3) && underlined(4) && underlined(11) && !underlined(12));
}

#[test]
fn the_pane_menu_lists_a_path_even_over_a_mouse_app() {
    let mut state = state_with(Some(&METHODS), TEXT, false);
    let opened = send(&mut state, MouseEventKind::Down(MouseButton::Right), 6);
    let id = path_request(&opened).expect("the menu asks");
    let labels = |state: &ClientShellState| match &state.overlay {
        Some(ClientShellOverlay::ContextMenu(menu)) => menu
            .items()
            .iter()
            .map(|item| item.label)
            .collect::<Vec<_>>(),
        _ => panic!("menu"),
    };
    assert!(!labels(&state).contains(&"Preview"));
    answer(&mut state, &id, target(PanePathKind::File, true));
    assert_eq!(
        &labels(&state)[..3],
        ["Preview", "Copy path", "Show in file manager"]
    );
    let mut outcome = ClientShellInput::default();
    state.activate_context_menu_item(1, &mut outcome);
    assert!(matches!(
        &outcome.actions[..],
        [ClientShellAction::ClipboardWrite(bytes)] if bytes == b"/work/notes.md"
    ));
}

#[test]
fn a_path_the_link_lookup_turned_down_still_opens() {
    // Scrolled back, a path on the top row may be the tail of a broken web link, so the
    // server is asked about a link first.
    let mut state = state(TEXT);
    let mut scrolled = path_surface("src/notes.md", false);
    scrolled.surface_revision += 1;
    scrolled.panes[0].scroll = Some(crate::protocol::PaneSurfaceScrollMetrics {
        offset_from_bottom: 0,
        max_offset_from_bottom: 50,
        viewport_rows: 2,
    });
    state.set_pane_surface(scrolled);
    state.compose(106, 20).unwrap();
    let down = send(&mut state, MouseEventKind::Down(MouseButton::Left), 6);
    let [(link, Method::PaneLinkActivate(_))] = &requests(&down)[..] else {
        panic!("the link lookup goes first");
    };
    let up = send(&mut state, MouseEventKind::Up(MouseButton::Left), 6);
    assert_eq!(path_request(&up), None);
    let (_, actions) = state.handle_endpoint_result(
        "boot-1",
        link,
        Ok(ResponseResult::PaneLinkActivated {
            url: None,
            handled: false,
        }),
    );
    let [ClientShellAction::ReplayMouse(events)] = &actions[..] else {
        panic!("the click goes back to the pane, got {actions:?}");
    };
    let replayed = state.replay_mouse_events(events.clone());
    assert!(path_request(&replayed).is_some());
}

#[test]
fn a_single_click_opens_only_after_the_double_click_window() {
    let mut state = state(TEXT);
    let before = std::time::Instant::now();
    let id = click(&mut state, 6).unwrap();
    let (_, actions) = answer_now(&mut state, &id, target(PanePathKind::File, true));
    assert!(actions.is_empty(), "not opened at once");
    let due = state.path_deadline().expect("the loop is woken for it");
    assert!(due >= before + DOUBLE_CLICK);
    assert!(state.timer_delay(due) == std::time::Duration::ZERO);
    let early = state.tick_path_clicks(before + DOUBLE_CLICK / 2);
    assert!(early.actions.is_empty());
    let opened = state.tick_path_clicks(due);
    assert!(matches!(
        &requests(&opened)[..],
        [(_, Method::PanePathOpen(_))]
    ));
    assert_eq!(state.path_deadline(), None);
}

#[test]
fn a_double_click_selects_the_word_and_opens_nothing() {
    let mut state = state(TEXT);
    let id = click(&mut state, 6).unwrap();
    let (_, actions) = answer_now(&mut state, &id, target(PanePathKind::File, true));
    assert!(actions.is_empty());
    let second = send(&mut state, MouseEventKind::Down(MouseButton::Left), 6);
    assert!(
        state.word_selection_gesture.is_some(),
        "the word is selected"
    );
    assert_eq!(path_request(&second), None);
    let up = send(&mut state, MouseEventKind::Up(MouseButton::Left), 6);
    assert_eq!(path_request(&up), None);
    let later = state.tick_path_clicks(std::time::Instant::now() + DOUBLE_CLICK);
    assert!(later.actions.is_empty());
}

#[test]
fn a_key_or_the_wheel_calls_a_waiting_click_off() {
    let key = |state: &mut ClientShellState| {
        state.handle_raw_events(vec![RawInputEvent::Key(crate::input::TerminalKey::new(
            crossterm::event::KeyCode::Char('x'),
            KeyModifiers::empty(),
        ))]);
    };
    let wheel = |state: &mut ClientShellState| {
        send(state, MouseEventKind::ScrollUp, 6);
    };
    for input in [&key as &dyn Fn(&mut ClientShellState), &wheel] {
        // While the server is still looking, and while the click waits.
        for answered_first in [false, true] {
            let mut state = state(TEXT);
            let id = click(&mut state, 6).unwrap();
            if answered_first {
                answer_now(&mut state, &id, target(PanePathKind::File, true));
                input(&mut state);
            } else {
                input(&mut state);
                answer_now(&mut state, &id, target(PanePathKind::File, true));
            }
            let later = state.tick_path_clicks(std::time::Instant::now() + DOUBLE_CLICK);
            assert!(later.actions.is_empty(), "answered first: {answered_first}");
        }
    }
}
