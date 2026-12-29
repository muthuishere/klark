//! Paths printed in panes (ADR 0017). The server says whether the pointed text is an existing
//! file or folder; the client underlines it, opens it on release and lists it in the pane's
//! menu. Nothing here takes a mouse event away from the pane: a press selects and drags as
//! before, and only a release where it started asks to open.

use std::time::{Duration, Instant};

use super::link_click::PaneCells;
use super::*;
use crate::api::schema::{
    Method, PaneLinkActivateParams, PaneLinkRegion, PanePathKind, PanePathOpenParams,
    PanePathTarget, ResponseResult, TabCreateParams,
};
use crate::config::PathClicksConfig;
use crate::protocol::SurfaceRect;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

/// How long the pointer rests on a cell before the server is asked about it.
const HOVER_REST: Duration = Duration::from_millis(150);
const RESOLVE_METHOD: &str = "pane.path.resolve";

/// A cell of a pane, with what it read as when the pointer was there.
#[derive(Debug)]
pub(super) struct PathPoint {
    pane_id: String,
    inner_rect: Rect,
    source_rect: SurfaceRect,
    offset_from_bottom: Option<u64>,
    row: u16,
    col: u16,
    seen: PaneCells,
}

impl PathPoint {
    fn same_cell(&self, other: &Self) -> bool {
        self.pane_id == other.pane_id
            && self.inner_rect == other.inner_rect
            && self.offset_from_bottom == other.offset_from_bottom
            && (self.row, self.col) == (other.row, other.col)
    }

    fn screen(&self) -> (u16, u16) {
        (self.inner_rect.x + self.col, self.inner_rect.y + self.row)
    }
}

pub(super) struct PathHover {
    point: PathPoint,
    regions: Vec<PaneLinkRegion>,
    /// Set while the pointer still has to rest.
    due: Option<Instant>,
}

#[derive(Debug)]
pub(super) enum PathIntent {
    Hover,
    /// A click; dropped when a later press moved the serial on.
    Open(u64),
    Menu,
}

#[derive(Default)]
pub(super) struct PathClicks {
    press: Option<PathPoint>,
    hover: Option<PathHover>,
    serial: u64,
    last_press: Option<ClientPaneClick>,
}

fn contains_cell(regions: &[PaneLinkRegion], col: u16, row: u16) -> bool {
    regions
        .iter()
        .any(|region| region.row == row && (region.start_col..=region.end_col).contains(&col))
}

impl ClientShellState {
    pub(super) fn reset_path_clicks(&mut self) {
        self.path_clicks = PathClicks::default();
    }

    fn path_resolve_supported(&self) -> bool {
        // Unlike link activation, an unknown method list means no: an older server must
        // see nothing new.
        self.endpoint_is_online(&self.active_endpoint_id)
            && self
                .endpoints
                .iter()
                .find(|endpoint| endpoint.endpoint_id == self.active_endpoint_id)
                .and_then(|endpoint| endpoint.methods.as_ref())
                .is_some_and(|methods| methods.iter().any(|method| method == RESOLVE_METHOD))
    }

    /// Whether this client may show things with the apps of the pane's machine.
    fn path_is_local(&self) -> bool {
        self.config.client_on_this_machine && self.active_endpoint_id.is_local()
    }

    /// The pane cell at `screen`, when a path there could be asked about. An app that reads
    /// the mouse keeps its own clicks and hovers; only the menu (`for_menu`) looks there.
    fn path_point(&self, screen: (u16, u16), for_menu: bool) -> Option<PathPoint> {
        if !self.config.mouse_capture
            || self.config.path_clicks == PathClicksConfig::Off
            || self.popup_terminal_id.is_some()
            || self.popup_pending
            || !self.path_resolve_supported()
        {
            return None;
        }
        let hit = self
            .hits
            .panes
            .iter()
            .find(|hit| contains(hit.inner_rect, screen))?;
        if hit.mouse_reporting && !for_menu {
            return None;
        }
        let surface = self.pane_surface.as_ref()?;
        let pane = surface
            .panes
            .iter()
            .find(|pane| pane.pane_id == hit.pane_id)?;
        let (col, row) = (screen.0 - hit.inner_rect.x, screen.1 - hit.inner_rect.y);
        let x = usize::from(pane.inner_rect.x) + usize::from(col);
        let y = usize::from(pane.inner_rect.y) + usize::from(row);
        let cell = surface
            .frame
            .cells
            .get(y * usize::from(surface.frame.width) + x)?;
        if cell.symbol.trim().is_empty() {
            return None;
        }
        Some(PathPoint {
            pane_id: hit.pane_id.clone(),
            inner_rect: hit.inner_rect,
            source_rect: pane.inner_rect,
            offset_from_bottom: pane.scroll.map(|scroll| scroll.offset_from_bottom),
            row,
            col,
            seen: PaneCells::around(surface, pane.inner_rect, row),
        })
    }

    /// Whether the pane still shows, at the same place, what `regions` read at `point`.
    fn path_cells_unchanged(&self, point: &PathPoint, regions: &[PaneLinkRegion]) -> bool {
        self.pane_surface.as_ref().is_some_and(|surface| {
            surface.panes.iter().any(|pane| {
                pane.pane_id == point.pane_id
                    && pane.inner_rect == point.source_rect
                    && pane.scroll.map(|scroll| scroll.offset_from_bottom)
                        == point.offset_from_bottom
            }) && point.seen.covers(regions)
                && point.seen.unchanged(surface, point.source_rect, regions)
        })
    }

    fn request_path(
        &mut self,
        point: PathPoint,
        intent: PathIntent,
        outcome: &mut ClientShellInput,
    ) {
        let params = PaneLinkActivateParams {
            pane_id: point.pane_id.clone(),
            viewport_row: point.row,
            col: point.col,
            // Busy panes change all the time; the cells are compared on the way back.
            content_revision: None,
            offset_from_bottom: point.offset_from_bottom,
        };
        self.push_endpoint_method_with_kind(
            Method::PanePathResolve(params),
            PendingEndpointKind::PanePathResolve { point, intent },
            outcome,
        );
    }

    /// Watches the left button and the pointer. The event goes on to the pane unchanged.
    pub(super) fn observe_path_mouse(
        &mut self,
        mouse: MouseEvent,
        on_web_link: bool,
        outcome: &mut ClientShellInput,
    ) {
        let screen = (mouse.column, mouse.row);
        let free = self.mode == ClientShellMode::Terminal
            && self.overlay.is_none()
            && !contains(self.hits.notification_toast, screen);
        match mouse.kind {
            MouseEventKind::Moved => {
                let point = free.then(|| self.path_point(screen, false)).flatten();
                self.move_path_hover(point, outcome);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.move_path_hover_away(outcome);
                self.path_clicks.press = None;
                // A newer press overrules a click still being looked up.
                self.path_clicks.serial = self.path_clicks.serial.wrapping_add(1);
                let click = self
                    .path_point(screen, false)
                    .filter(|_| free && !on_web_link && mouse.modifiers.is_empty());
                let Some(point) = click else {
                    self.path_clicks.last_press = None;
                    return;
                };
                let now = ClientPaneClick {
                    pane_id: point.pane_id.clone(),
                    viewport_row: point.row,
                    col: point.col,
                    at: Instant::now(),
                };
                // The second press of a double-click selects a word; it opens nothing.
                let repeated = self
                    .path_clicks
                    .last_press
                    .take()
                    .is_some_and(|previous| previous.is_double_click_for(&now));
                self.path_clicks.last_press = Some(now);
                if !repeated {
                    self.path_clicks.press = Some(point);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if self
                    .path_clicks
                    .press
                    .as_ref()
                    .is_some_and(|press| press.screen() != screen)
                {
                    self.path_clicks.press = None;
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let Some(press) = self.path_clicks.press.take() else {
                    return;
                };
                if free && press.screen() == screen {
                    let serial = self.path_clicks.serial;
                    self.request_path(press, PathIntent::Open(serial), outcome);
                }
            }
            _ => self.move_path_hover_away(outcome),
        }
    }

    fn move_path_hover_away(&mut self, outcome: &mut ClientShellInput) {
        self.move_path_hover(None, outcome);
    }

    fn move_path_hover(&mut self, point: Option<PathPoint>, outcome: &mut ClientShellInput) {
        if let (Some(hover), Some(point)) = (self.path_clicks.hover.as_mut(), point.as_ref()) {
            let still_underlined = !hover.regions.is_empty()
                && hover.point.pane_id == point.pane_id
                && hover.point.offset_from_bottom == point.offset_from_bottom
                && contains_cell(&hover.regions, point.col, point.row);
            if hover.point.same_cell(point) || still_underlined {
                return;
            }
        }
        outcome.repaint |= self
            .path_clicks
            .hover
            .take()
            .is_some_and(|hover| !hover.regions.is_empty());
        self.path_clicks.hover = point.map(|point| PathHover {
            point,
            regions: Vec::new(),
            due: Some(Instant::now() + HOVER_REST),
        });
    }

    /// When the client loop should next wake for a resting pointer.
    pub(super) fn path_hover_deadline(&self) -> Option<Instant> {
        self.path_clicks.hover.as_ref().and_then(|hover| hover.due)
    }

    /// Asks about the cell the pointer has rested on.
    pub(crate) fn tick_path_hover(&mut self, now: Instant) -> ClientShellInput {
        let mut outcome = ClientShellInput::default();
        let rested = self.path_hover_deadline().is_some_and(|due| due <= now);
        let busy = self
            .pending_requests
            .values()
            .any(|pending| matches!(pending.kind, PendingEndpointKind::PanePathResolve { .. }));
        if !rested || busy {
            return outcome;
        }
        let Some(screen) = self
            .path_clicks
            .hover
            .as_mut()
            .and_then(|hover| hover.due.take().map(|_| hover.point.screen()))
        else {
            return outcome;
        };
        // A web link there keeps the pointer's attention.
        if self.hovered_link_regions(screen).is_some() || self.overlay.is_some() {
            return outcome;
        }
        if let Some(point) = self.path_point(screen, false) {
            self.request_path(point, PathIntent::Hover, &mut outcome);
        }
        outcome
    }

    /// The pane's right-click menu opened at `screen`: ask whether there is a path to list.
    pub(super) fn request_menu_path(&mut self, screen: (u16, u16), outcome: &mut ClientShellInput) {
        if let Some(point) = self.path_point(screen, true) {
            self.request_path(point, PathIntent::Menu, outcome);
        }
    }

    pub(super) fn complete_path_resolve(
        &mut self,
        point: PathPoint,
        intent: PathIntent,
        result: Result<ResponseResult, ClientShellEndpointError>,
    ) -> (bool, Vec<ClientShellAction>) {
        let found = match result {
            Ok(ResponseResult::PanePathResolved {
                regions,
                target: Some(target),
            }) if regions.iter().all(|region| {
                region.row < point.inner_rect.height
                    && region.start_col <= region.end_col
                    && region.end_col < point.inner_rect.width
            }) && contains_cell(&regions, point.col, point.row)
                && self.path_cells_unchanged(&point, &regions) =>
            {
                Some((regions, target))
            }
            _ => None,
        };
        let Some((regions, target)) = found else {
            return (false, Vec::new());
        };
        match intent {
            PathIntent::Hover => {
                let Some(hover) = self
                    .path_clicks
                    .hover
                    .as_mut()
                    .filter(|hover| hover.point.same_cell(&point))
                else {
                    return (false, Vec::new());
                };
                hover.regions = regions;
                (true, Vec::new())
            }
            PathIntent::Open(serial) => {
                let free = serial == self.path_clicks.serial
                    && self.mode == ClientShellMode::Terminal
                    && self.overlay.is_none()
                    && self.popup_terminal_id.is_none();
                if !free {
                    return (false, Vec::new());
                }
                let mut outcome = ClientShellInput::default();
                self.open_path(&point.pane_id, target, &mut outcome);
                (outcome.repaint, outcome.actions)
            }
            PathIntent::Menu => {
                let Some(ClientShellOverlay::ContextMenu(menu)) = self.overlay.as_mut() else {
                    return (false, Vec::new());
                };
                let before = menu.items().len();
                let local =
                    self.config.client_on_this_machine && self.active_endpoint_id.is_local();
                let ClientContextMenuTarget::Pane { pane_id, path, .. } = &mut menu.target else {
                    return (false, Vec::new());
                };
                if *pane_id != point.pane_id {
                    return (false, Vec::new());
                }
                *path = Some(ContextMenuPath { target, local });
                // Keep the highlight on the item the person had chosen.
                if menu.highlighted > 0 {
                    menu.highlighted += menu.items().len() - before;
                }
                (true, Vec::new())
            }
        }
    }

    /// Opens a clicked path as `[terminal] path_clicks` says.
    fn open_path(&mut self, pane_id: &str, target: PanePathTarget, outcome: &mut ClientShellInput) {
        if self.config.path_clicks == PathClicksConfig::System
            && self.path_is_local()
            && target.openable
        {
            outcome
                .actions
                .push(ClientShellAction::OpenPath(target.path));
            return;
        }
        // Not safe to hand to an app, or not on this screen: klark shows it itself.
        self.preview_path(pane_id, target, outcome);
    }

    /// A folder gets a tab in the pane's workspace; anything else the preview popup.
    pub(super) fn preview_path(
        &mut self,
        pane_id: &str,
        target: PanePathTarget,
        outcome: &mut ClientShellInput,
    ) {
        if target.kind == PanePathKind::Dir {
            let workspace_id = self.snapshot.as_deref().and_then(|snapshot| {
                snapshot
                    .panes
                    .iter()
                    .find(|pane| pane.pane_id == pane_id)
                    .map(|pane| pane.workspace_id.clone())
            });
            if let Some(workspace_id) = workspace_id {
                self.push_endpoint_method(
                    Method::TabCreate(TabCreateParams {
                        workspace_id: Some(workspace_id),
                        cwd: Some(target.path),
                        focus: true,
                        label: None,
                        env: Default::default(),
                    }),
                    outcome,
                );
            }
            return;
        }
        let local = self.path_is_local();
        self.push_endpoint_method(
            Method::PanePathOpen(PanePathOpenParams {
                path: target.path,
                line: target.line,
                column: target.column,
                local,
            }),
            outcome,
        );
    }

    /// The underlined cells of the hovered path, on screen, while they still read the same.
    fn path_underline(&self) -> Option<(Rect, &[PaneLinkRegion])> {
        let hover = self.path_clicks.hover.as_ref()?;
        (!hover.regions.is_empty()
            && self.mode == ClientShellMode::Terminal
            && self.overlay.is_none()
            && self.popup_terminal_id.is_none()
            && self.path_cells_unchanged(&hover.point, &hover.regions))
        .then_some((hover.point.inner_rect, hover.regions.as_slice()))
    }

    pub(super) fn path_hover_blocks_patch(
        &self,
        patch: &crate::protocol::PaneSurfacePatch,
    ) -> bool {
        self.path_clicks.hover.as_ref().is_some_and(|hover| {
            !hover.regions.is_empty()
                && patch
                    .panes
                    .iter()
                    .any(|pane| pane.pane_id == hover.point.pane_id)
        })
    }

    pub(super) fn render_path_hover(
        &self,
        frame: &mut FrameData,
        occlusion: &mut crate::kitty_graphics::surface::Occlusion,
    ) {
        if let Some((rect, regions)) = self.path_underline() {
            super::link_hover::underline(frame, occlusion, rect, regions);
        }
    }
}
