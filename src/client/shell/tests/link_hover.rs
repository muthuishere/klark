use super::*;

fn hover_state() -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(snapshot()));
    state.set_endpoint_methods(Some(vec!["pane.link.resolve".into()]));
    state.set_pane_surface(surface());
    state.compose(106, 20).unwrap();
    state
}

fn hover_mouse(state: &ClientShellState, col: u16, row: u16) -> MouseEvent {
    let pane = &state.hits.panes[0];
    MouseEvent {
        kind: MouseEventKind::Moved,
        column: pane.inner_rect.x + col,
        row: pane.inner_rect.y + row,
        modifiers: KeyModifiers::CONTROL,
    }
}

fn hover_request(outcome: &ClientShellInput) -> String {
    let [ClientShellAction::Endpoint { request, .. }] = &outcome.actions[..] else {
        panic!("expected one side-effect-free link resolution");
    };
    assert!(matches!(
        request.method,
        crate::api::schema::Method::PaneLinkResolve(_)
    ));
    request.id.clone()
}

fn resolve_hover(state: &mut ClientShellState, id: &str) -> bool {
    let (repaint, actions) = state.handle_endpoint_result(
        "boot-1",
        id,
        Ok(crate::api::schema::ResponseResult::PaneLinkResolved {
            regions: vec![
                crate::api::schema::PaneLinkRegion {
                    row: 0,
                    start_col: 1,
                    end_col: 3,
                },
                crate::api::schema::PaneLinkRegion {
                    row: 1,
                    start_col: 0,
                    end_col: 2,
                },
            ],
        }),
    );
    assert!(
        actions.is_empty(),
        "hover must never open a URL or activate a plugin"
    );
    repaint
}

#[test]
fn ctrl_hover_underlines_wrapped_segments_and_caches_the_link() {
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    let frame = state.compose(106, 20).unwrap();
    let pane = &state.hits.panes[0];
    let underlined = |col, row| {
        frame.cells[usize::from(pane.inner_rect.y + row) * usize::from(frame.width)
            + usize::from(pane.inner_rect.x + col)]
        .modifier
            & Modifier::UNDERLINED.bits()
            != 0
    };
    assert!(!underlined(0, 0));
    assert!(underlined(1, 0));
    assert!(underlined(3, 0));
    assert!(underlined(0, 1));
    assert!(underlined(2, 1));
    assert!(!underlined(3, 1));
    let moved = hover_mouse(&state, 2, 1);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(moved)]);
    assert!(outcome.actions.is_empty());
    assert!(!outcome.repaint);
    assert!(state.selection.is_none());
}

#[test]
fn ctrl_hover_pending_request_does_not_block_another_endpoint_with_the_same_boot_id() {
    use crate::client::endpoint::{
        ClientEndpointId, ClientEndpointStatus, ProfileId, SavedSshEndpoint,
    };
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let old_id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    let profile = SavedSshEndpoint {
        id: ProfileId::parse("0123456789abcdef0123456789abcdef").unwrap(),
        label: "Other connection".into(),
        target: "host".into(),
        session: "default".into(),
        enabled: true,
    };
    let endpoint = ClientEndpointId::Ssh(profile.id.clone());
    state.set_endpoint_catalog(&[profile]);
    state.set_endpoint_status(&endpoint, ClientEndpointStatus::Online);
    state.set_endpoint_snapshot(&endpoint, Box::new(snapshot()));
    assert!(state.activate_endpoint_projection(&endpoint));
    assert!(
        state.pending_requests.is_empty(),
        "endpoint switches retire old requests"
    );
    state.set_endpoint_methods(Some(vec!["pane.link.resolve".into()]));
    state.set_pane_surface(surface());
    state.compose(106, 20).unwrap();
    let mouse = hover_mouse(&state, 1, 0);
    let new_id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(
        !resolve_hover(&mut state, &old_id),
        "old endpoint must not paint here"
    );
    assert!(resolve_hover(&mut state, &new_id));
}

#[test]
fn ctrl_hover_coalesces_motion_and_ignores_old_replies() {
    let mut state = hover_state();
    let first = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(first)]));
    for col in [2, 3, 0] {
        let mouse = hover_mouse(&state, col, 1);
        assert!(state
            .handle_raw_events(vec![RawInputEvent::Mouse(mouse)])
            .actions
            .is_empty());
    }
    let (repaint, actions) = state.handle_endpoint_result(
        "boot-1",
        &id,
        Ok(crate::api::schema::ResponseResult::PaneLinkResolved { regions: vec![] }),
    );
    assert!(!repaint);
    assert!(
        matches!(
            &actions[..],
            [ClientShellAction::Endpoint { request, .. }]
                if matches!(&request.method, crate::api::schema::Method::PaneLinkResolve(params)
                    if params.viewport_row == 1 && params.col == 0)
        ),
        "only the latest pointer position should be queried"
    );
    assert!(state.link_hover.as_ref().unwrap().regions.is_empty());
}

#[test]
fn ctrl_hover_clears_on_release_content_change_and_focus_loss() {
    for clear in 1..4 {
        let mut state = hover_state();
        let mouse = hover_mouse(&state, 1, 0);
        let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
        assert!(resolve_hover(&mut state, &id));
        match clear {
            1 => {
                let mut next = surface();
                next.surface_revision += 1;
                next.panes[0].content_revision += 2;
                next.frame.cells[1].symbol = "x".into();
                state.set_pane_surface(next);
            }
            2 => {
                state.handle_raw_events(vec![RawInputEvent::OuterFocusLost]);
            }
            _ => {
                state.handle_raw_events(vec![RawInputEvent::Key(
                    crate::input::TerminalKey::new(
                        KeyCode::Modifier(crossterm::event::ModifierKeyCode::LeftControl),
                        KeyModifiers::empty(),
                    )
                    .with_kind(crossterm::event::KeyEventKind::Release),
                )]);
            }
        }
        assert!(state.link_hover.is_none());
    }
}

#[test]
fn ctrl_hover_content_patch_removes_all_old_underlines() {
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    state.compose(106, 20).unwrap();
    let mut pane = surface().panes.remove(0);
    pane.content_revision = 2;
    let patch = crate::protocol::PaneSurfacePatch {
        boot_id: "boot-1".into(),
        projection_revision: 1,
        base_surface_revision: 1,
        surface_revision: 2,
        rows: vec![crate::protocol::PaneSurfacePatchRow {
            x: 1,
            y: 0,
            cells: vec![surface().frame.cells[0].clone()],
        }],
        panes: vec![pane],
        cursor: None,
    };
    assert!(matches!(
        state.apply_pane_surface_patch(patch),
        ClientPaneSurfacePatchOutcome::Applied(None)
    ));
    assert!(state.link_hover.is_none());
    let frame = state.compose(106, 20).unwrap();
    let pane = &state.hits.panes[0];
    for row in 0..2 {
        for col in 0..4 {
            let idx = usize::from(pane.inner_rect.y + row) * usize::from(frame.width)
                + usize::from(pane.inner_rect.x + col);
            assert_eq!(frame.cells[idx].modifier & Modifier::UNDERLINED.bits(), 0);
        }
    }
}

#[test]
fn ctrl_hover_preserves_fast_patches_for_other_panes() {
    let mut state = hover_state();
    let mut next = surface();
    next.surface_revision = 2;
    next.frame.height = 4;
    next.frame.cells.extend(next.frame.cells.clone());
    let mut other = next.panes[0].clone();
    other.pane_id = "pane_2".into();
    other.rect.y = 2;
    other.inner_rect.y = 2;
    next.panes.push(other.clone());
    state.set_pane_surface(next);
    state.compose(106, 20).unwrap();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    state.compose(106, 20).unwrap();
    other.content_revision = 2;
    let patch = crate::protocol::PaneSurfacePatch {
        boot_id: "boot-1".into(),
        projection_revision: 1,
        base_surface_revision: 2,
        surface_revision: 3,
        rows: vec![crate::protocol::PaneSurfacePatchRow {
            x: 0,
            y: 2,
            cells: vec![surface().frame.cells[0].clone()],
        }],
        panes: vec![other],
        cursor: None,
    };
    assert!(matches!(
        state.apply_pane_surface_patch(patch),
        ClientPaneSurfacePatchOutcome::Applied(Some(_))
    ));
    assert!(!state.link_hover.as_ref().unwrap().regions.is_empty());
}

#[test]
fn ctrl_hover_ignores_late_reply_after_pointer_leaves() {
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        column: 0,
        row: 0,
        ..mouse
    })]);
    assert!(!resolve_hover(&mut state, &id));
    assert!(state.link_hover.is_none());

    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    state.config.mouse_capture = false;
    assert!(!resolve_hover(&mut state, &id));
    let ignored = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(
        ignored.actions.is_empty(),
        "native links must not request Klark hover"
    );
    assert!(state.link_hover.is_none());
}

#[test]
fn ctrl_hover_is_silent_when_unsupported_or_rejected() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mouse = hover_mouse(&state, 1, 0);
    assert!(state
        .handle_raw_events(vec![RawInputEvent::Mouse(mouse)])
        .actions
        .is_empty());
    assert!(state.visible_endpoint_notice.is_none());
    state.set_endpoint_methods(Some(vec!["pane.link.resolve".into()]));
    state.clear_link_hover();
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    state.handle_endpoint_result(
        "boot-1",
        &id,
        Err(ClientShellEndpointError {
            code: Some("endpoint_timeout".into()),
            message: "timeout".into(),
        }),
    );
    assert!(state.visible_endpoint_notice.is_none());
}

#[test]
fn ctrl_hover_explicit_wide_label_includes_the_spacer_cell() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("https://example.com/".into());
    next.frame.cells[1].symbol = "界".into();
    next.frame.cells[1].hyperlink = Some(0);
    next.frame.cells[2].symbol = "".into();
    state.set_pane_surface(next);
    let mouse = hover_mouse(&state, 2, 0);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(outcome.actions.is_empty());
    assert!(outcome.repaint);
    let regions = &state.link_hover.as_ref().unwrap().regions;
    assert_eq!(regions.len(), 1);
    assert_eq!((regions[0].start_col, regions[0].end_col), (1, 2));
}

#[test]
#[ignore = "non-gating fixed-geometry hover composition profile"]
fn ctrl_hover_render_scale_profile() {
    for count in [1, 15] {
        let mut state = hover_state();
        let mut next = surface();
        next.surface_revision += 1;
        next.frame =
            FrameData::from_ratatui_buffer(&Buffer::with_lines(vec!["x".repeat(120); 30]), None);
        let template = next.panes[0].clone();
        next.panes.clear();
        for index in 0..count {
            let mut pane = template.clone();
            pane.pane_id = format!("pane_{index}");
            pane.inner_rect = SurfaceRect {
                x: if count == 1 { 0 } else { (index % 5) * 24 },
                y: if count == 1 { 0 } else { (index / 5) * 10 },
                width: if count == 1 { 120 } else { 24 },
                height: if count == 1 { 30 } else { 10 },
            };
            pane.rect = pane.inner_rect;
            next.panes.push(pane);
        }
        state.set_pane_surface(next);
        state.compose(146, 32).unwrap();
        for active in [false, true] {
            if active {
                let pane = state.hits.panes.last().unwrap();
                let mouse = MouseEvent {
                    kind: MouseEventKind::Moved,
                    column: pane.inner_rect.x + 1,
                    row: pane.inner_rect.y,
                    modifiers: KeyModifiers::CONTROL,
                };
                let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
                assert!(resolve_hover(&mut state, &id));
            }
            let mut samples = Vec::new();
            for _ in 0..200 {
                let started = std::time::Instant::now();
                std::hint::black_box(state.compose(146, 32).unwrap());
                samples.push(started.elapsed().as_micros());
            }
            samples.sort_unstable();
            eprintln!(
                "ctrl-hover panes={count} active={active} median_us={} p95_us={}",
                samples[100], samples[190]
            );
            assert!(
                state.pending_requests.is_empty(),
                "composition must never resolve links"
            );
        }
    }
}

#[test]
fn ctrl_hover_groups_contiguous_same_destination_cells_without_server_query() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("https://example.com/".into());
    for idx in 1..7 {
        next.frame.cells[idx].hyperlink = Some(0);
    }
    state.set_pane_surface(next);
    let mouse = hover_mouse(&state, 1, 0);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(outcome.actions.is_empty());
    assert!(outcome.repaint);
    assert_eq!(state.link_hover.as_ref().unwrap().regions.len(), 2);

    let mut next = state.pane_surface.as_ref().unwrap().clone();
    next.surface_revision += 1;
    next.panes[0].content_revision += 2;
    next.frame.cells[3].hyperlink = None;
    state.set_pane_surface(next);
    state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    let regions = &state.link_hover.as_ref().unwrap().regions;
    assert_eq!(regions.len(), 1, "an unlinked gap must stop grouping");
    assert_eq!(
        (regions[0].row, regions[0].start_col, regions[0].end_col),
        (0, 1, 2)
    );
}

/// A server that resolves and activates links, so a click can reach it.
fn click_state() -> ClientShellState {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![
        "pane.link.resolve".into(),
        "pane.link.activate".into(),
    ]));
    state
}

fn plain(mouse: MouseEvent) -> MouseEvent {
    MouseEvent {
        modifiers: KeyModifiers::empty(),
        ..mouse
    }
}

#[test]
fn plain_hover_underlines_a_link_without_ctrl() {
    let mut state = hover_state();
    let mouse = plain(hover_mouse(&state, 1, 0));
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    assert!(state.hovered_link_at((mouse.column, mouse.row)));
    // Moving within the link keeps it, with no new request.
    let moved = plain(hover_mouse(&state, 3, 0));
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(moved)]);
    assert!(outcome.actions.is_empty());
    assert!(state.link_hover.is_some());
}

fn link_activation(outcome: &ClientShellInput) -> bool {
    outcome.actions.iter().any(|action| {
        matches!(
            action,
            ClientShellAction::Endpoint { request, .. }
                if matches!(request.method, crate::api::schema::Method::PaneLinkActivate(_))
        )
    })
}

#[test]
fn plain_click_on_a_hovered_link_opens_it() {
    let mut state = click_state();
    let mouse = plain(hover_mouse(&state, 2, 0));
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    assert!(state.hovered_link_at((mouse.column, mouse.row)), "hover");
    let down = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        ..mouse
    };
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(down)]);
    assert!(link_activation(&outcome), "{:?}", outcome.actions);
}

#[test]
fn plain_click_off_a_link_is_an_ordinary_click() {
    let mut state = click_state();
    let mouse = plain(hover_mouse(&state, 2, 0));
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    // Column 8 of row 0 is outside the resolved link regions.
    let off = plain(hover_mouse(&state, 8, 0));
    let down = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        ..off
    };
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(down)]);
    assert!(!link_activation(&outcome), "{:?}", outcome.actions);
    // Never resolved: a plain click does not ask the server either.
    let mut fresh = click_state();
    let down = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        ..plain(hover_mouse(&fresh, 2, 0))
    };
    let outcome = fresh.handle_raw_events(vec![RawInputEvent::Mouse(down)]);
    assert!(!link_activation(&outcome), "{:?}", outcome.actions);
}

const LINK_ROW: &str = "see https://example.com/page now  ";

/// A two-row pane: `rows` as text, at the given content revision.
fn link_surface(rows: [&str; 2], revision: u64) -> PaneSurfaceFrame {
    let buffer = Buffer::with_lines(rows);
    let width = buffer.area.width;
    let mut next = surface();
    next.surface_revision = revision + 1;
    next.frame = FrameData::from_ratatui_buffer_with_hyperlinks(&buffer, None, &[]);
    next.panes[0].content_revision = revision;
    next.panes[0].rect.width = width;
    next.panes[0].inner_rect.width = width;
    next
}

fn link_state(rows: [&str; 2]) -> ClientShellState {
    let mut state = click_state();
    state.set_pane_surface(link_surface(rows, 2));
    state.compose(106, 20).unwrap();
    state
}

fn press(state: &ClientShellState, col: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        ..plain(hover_mouse(state, col, row))
    }
}

fn click(state: &mut ClientShellState, mouse: MouseEvent) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)])
}

fn activation(actions: &[ClientShellAction]) -> (String, u64) {
    actions
        .iter()
        .find_map(|action| match action {
            ClientShellAction::Endpoint { request, .. } => match &request.method {
                crate::api::schema::Method::PaneLinkActivate(params) => Some((
                    request.id.clone(),
                    params.content_revision.expect("pinned revision"),
                )),
                _ => None,
            },
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected a link activation: {actions:?}"))
}

fn stale(state: &mut ClientShellState, id: &str) -> Vec<ClientShellAction> {
    state
        .handle_endpoint_result(
            "boot-1",
            id,
            Err(ClientShellEndpointError {
                code: Some("stale_content".into()),
                message: "pane content changed".into(),
            }),
        )
        .1
}

fn opened(state: &mut ClientShellState, id: &str) -> Vec<ClientShellAction> {
    state
        .handle_endpoint_result(
            "boot-1",
            id,
            Ok(crate::api::schema::ResponseResult::PaneLinkActivated {
                url: Some("https://example.com/page".into()),
                handled: false,
            }),
        )
        .1
}

fn underlined(state: &mut ClientShellState, col: u16, row: u16) -> bool {
    let frame = state.compose(106, 20).unwrap();
    let pane = &state.hits.panes[0];
    frame.cells[usize::from(pane.inner_rect.y + row) * usize::from(frame.width)
        + usize::from(pane.inner_rect.x + col)]
    .modifier
        & Modifier::UNDERLINED.bits()
        != 0
}

#[test]
fn output_away_from_a_hovered_link_keeps_the_fast_patch_path() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let mouse = plain(hover_mouse(&state, 8, 0));
    let id = hover_request(&click(&mut state, mouse));
    state.handle_endpoint_result(
        "boot-1",
        &id,
        Ok(crate::api::schema::ResponseResult::PaneLinkResolved {
            regions: vec![crate::api::schema::PaneLinkRegion {
                row: 0,
                start_col: 4,
                end_col: 27,
            }],
        }),
    );
    state.compose(106, 20).unwrap();
    let next = link_surface([LINK_ROW, "spinner 2"], 4);
    let width = usize::from(next.frame.width);
    let patch = crate::protocol::PaneSurfacePatch {
        boot_id: "boot-1".into(),
        projection_revision: 1,
        base_surface_revision: 3,
        surface_revision: 4,
        rows: vec![crate::protocol::PaneSurfacePatchRow {
            x: 0,
            y: 1,
            cells: next.frame.cells[width..].to_vec(),
        }],
        panes: next.panes.clone(),
        cursor: None,
    };
    assert!(matches!(
        state.apply_pane_surface_patch(patch),
        ClientPaneSurfacePatchOutcome::Applied(Some(_))
    ));
    assert!(underlined(&mut state, 8, 0));
}

#[test]
fn click_without_any_hover_opens_a_link() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let outcome = click(&mut state, down);
    let (id, revision) = activation(&outcome.actions);
    assert_eq!(revision, 2);
    click(
        &mut state,
        MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            ..down
        },
    );
    assert!(matches!(
        &opened(&mut state, &id)[..],
        [ClientShellAction::OpenSafeWebUrl(url)] if url == "https://example.com/page"
    ));
}

#[test]
fn click_without_hover_on_the_second_row_of_a_wrapped_link_asks_the_server() {
    let mut state = link_state([
        "see https://example.com/a/very-",
        "  long/page               ",
    ]);
    let down = press(&state, 4, 1);
    activation(&click(&mut state, down).actions);
}

#[test]
fn click_after_output_elsewhere_in_the_pane_still_opens_the_hovered_link() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let mouse = plain(hover_mouse(&state, 8, 0));
    let id = hover_request(&click(&mut state, mouse));
    state.handle_endpoint_result(
        "boot-1",
        &id,
        Ok(crate::api::schema::ResponseResult::PaneLinkResolved {
            regions: vec![crate::api::schema::PaneLinkRegion {
                row: 0,
                start_col: 4,
                end_col: 27,
            }],
        }),
    );
    state.set_pane_surface(link_surface([LINK_ROW, "spinner 2"], 4));
    assert!(
        underlined(&mut state, 8, 0),
        "underline must not flicker off"
    );
    assert!(state.hovered_link_at((mouse.column, mouse.row)));
    let down = press(&state, 8, 0);
    assert_eq!(activation(&click(&mut state, down).actions).1, 4);
}

#[test]
fn stale_activation_retries_with_the_fresh_revision_while_the_link_is_unchanged() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let (id, _) = activation(&click(&mut state, down).actions);
    // The client has not seen the newer output yet: the retry waits for it.
    assert!(stale(&mut state, &id).is_empty());
    let up = MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        ..down
    };
    assert!(
        click(&mut state, up).actions.is_empty(),
        "the release is held"
    );
    state.set_pane_surface(link_surface([LINK_ROW, "spinner 2"], 4));
    let (id, revision) = activation(&state.retry_link_click().actions);
    assert_eq!(revision, 4);
    // Already newer on the client: retried at once.
    state.set_pane_surface(link_surface([LINK_ROW, "spinner 3"], 6));
    let (id, revision) = activation(&stale(&mut state, &id));
    assert_eq!(revision, 6);
    assert!(matches!(
        &opened(&mut state, &id)[..],
        [ClientShellAction::OpenSafeWebUrl(_)]
    ));
    assert!(state.retry_link_click().actions.is_empty());
}

#[test]
fn stale_activation_gives_up_after_three_retries_with_a_notice() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let (mut id, _) = activation(&click(&mut state, down).actions);
    for revision in [4, 6, 8] {
        state.set_pane_surface(link_surface([LINK_ROW, "spinner"], revision));
        id = activation(&stale(&mut state, &id)).0;
    }
    state.set_pane_surface(link_surface([LINK_ROW, "spinner"], 10));
    assert!(stale(&mut state, &id).is_empty());
    assert!(state.retry_link_click().actions.is_empty());
    assert!(state.visible_endpoint_notice.is_some());
}

#[test]
fn stale_activation_never_opens_a_link_that_replaced_the_clicked_one() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let (id, _) = activation(&click(&mut state, down).actions);
    assert!(stale(&mut state, &id).is_empty());
    state.set_pane_surface(link_surface(
        ["see https://example.org/evil now  ", "spinner"],
        4,
    ));
    assert!(state.retry_link_click().actions.is_empty());
}

#[test]
fn click_on_plain_text_beside_a_link_has_no_server_round_trip() {
    for col in [0, 30] {
        let mut state = link_state([LINK_ROW, "plain words"]);
        let down = press(&state, col, 0);
        let outcome = click(&mut state, down);
        assert!(!link_activation(&outcome), "column {col}");
    }
    let mut state = link_state([LINK_ROW, "plain words"]);
    let down = press(&state, 2, 1);
    assert!(!link_activation(&click(&mut state, down)));
}

#[test]
fn dragging_from_a_link_selects_instead_of_opening() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let (id, _) = activation(&click(&mut state, down).actions);
    let drag = MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: down.column + 6,
        ..down
    };
    assert!(click(&mut state, drag).actions.is_empty());
    assert!(matches!(
        &opened(&mut state, &id)[..],
        [ClientShellAction::ReplayMouse(events)] if events.len() == 2
    ));
}

#[test]
fn a_fast_reply_opens_on_release_and_still_allows_a_drag() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let up = MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        ..down
    };
    let (id, _) = activation(&click(&mut state, down).actions);
    assert!(
        opened(&mut state, &id).is_empty(),
        "the button is still down"
    );
    assert!(matches!(
        &click(&mut state, up).actions[..],
        [ClientShellAction::OpenSafeWebUrl(_)]
    ));

    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let (id, _) = activation(&click(&mut state, down).actions);
    opened(&mut state, &id);
    let drag = MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: down.column + 6,
        ..down
    };
    let release = MouseEvent {
        column: drag.column,
        ..up
    };
    let mut actions = click(&mut state, drag).actions;
    assert!(state.selection.is_some(), "the drag selects text");
    actions.extend(click(&mut state, release).actions);
    assert!(!actions
        .iter()
        .any(|action| matches!(action, ClientShellAction::OpenSafeWebUrl(_))));
}

#[test]
fn double_click_on_a_link_opens_it_once() {
    let mut state = link_state([LINK_ROW, "spinner 1"]);
    let down = press(&state, 8, 0);
    let (id, _) = activation(&click(&mut state, down).actions);
    let up = MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        ..down
    };
    click(&mut state, up);
    opened(&mut state, &id);
    for _ in 0..2 {
        assert!(!link_activation(&click(&mut state, down)));
        click(&mut state, up);
    }
}
