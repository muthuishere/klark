//! Clicking a pane link. The server decides what a click opens; the client decides from its own
//! frame cells whether a click may be on a link, and retries an activation that lost a race
//! with new pane output as long as the clicked cells still read the same.

use super::*;
use crate::api::schema::PaneLinkActivateParams;
use crate::protocol::SurfaceRect;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

const LINK_CLICK_RETRIES: u8 = 3;
/// A retry that has waited this long for newer pane output is forgotten.
const LINK_CLICK_PARK_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);
/// A hard-broken link is looked for this many rows above and below the pointer.
pub(super) const LINK_ROWS_REACH: u16 = 8;

/// A copy of some rows of one pane, to tell whether cells changed since.
#[derive(Debug)]
pub(super) struct PaneCells {
    width: u16,
    first_row: u16,
    cells: Vec<CellText>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CellText {
    symbol: String,
    uri: Option<String>,
}

fn cell_text(
    surface: &PaneSurfaceFrame,
    rect: SurfaceRect,
    col: u16,
    row: u16,
) -> Option<CellText> {
    if col >= rect.width || row >= rect.height {
        return None;
    }
    let x = usize::from(rect.x) + usize::from(col);
    let y = usize::from(rect.y) + usize::from(row);
    if x >= usize::from(surface.frame.width) || y >= usize::from(surface.frame.height) {
        return None;
    }
    let cell = surface
        .frame
        .cells
        .get(y * usize::from(surface.frame.width) + x)?;
    Some(CellText {
        symbol: cell.symbol.to_string(),
        uri: cell
            .hyperlink
            .and_then(|id| surface.frame.hyperlinks.get(id as usize))
            .map(|uri| uri.to_string()),
    })
}

impl PaneCells {
    pub(super) fn around(surface: &PaneSurfaceFrame, rect: SurfaceRect, row: u16) -> Self {
        let first_row = row.saturating_sub(LINK_ROWS_REACH);
        let end_row = row.saturating_add(LINK_ROWS_REACH + 1).min(rect.height);
        let cells = (first_row..end_row)
            .flat_map(|row| (0..rect.width).map(move |col| (col, row)))
            .filter_map(|(col, row)| cell_text(surface, rect, col, row))
            .collect();
        Self {
            width: rect.width,
            first_row,
            cells,
        }
    }

    /// Whether every row of `regions` was copied.
    pub(super) fn covers(&self, regions: &[crate::api::schema::PaneLinkRegion]) -> bool {
        let rows = self.cells.len() / usize::from(self.width.max(1));
        regions.iter().all(|region| {
            region
                .row
                .checked_sub(self.first_row)
                .is_some_and(|row| usize::from(row) < rows)
        })
    }

    /// Whether every cell of `regions` was copied and still reads the same.
    pub(super) fn unchanged(
        &self,
        surface: &PaneSurfaceFrame,
        rect: SurfaceRect,
        regions: &[crate::api::schema::PaneLinkRegion],
    ) -> bool {
        rect.width == self.width
            && regions.iter().all(|region| {
                (region.start_col..=region.end_col).all(|col| {
                    let Some(row) = region.row.checked_sub(self.first_row) else {
                        return false;
                    };
                    let index = usize::from(row) * usize::from(self.width) + usize::from(col);
                    let now = cell_text(surface, rect, col, region.row);
                    now.is_some() && self.cells.get(index) == now.as_ref()
                })
            })
    }
}

/// The cells a click was aimed at.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct LinkGuard(Vec<(u16, u16, CellText)>);

impl LinkGuard {
    fn unchanged(&self, surface: &PaneSurfaceFrame, rect: SurfaceRect) -> bool {
        self.0
            .iter()
            .all(|(col, row, seen)| cell_text(surface, rect, *col, *row).as_ref() == Some(seen))
    }
}

pub(super) struct LinkClick {
    pub(super) request_id: Option<String>,
    pane_id: String,
    inner_rect: Rect,
    viewport_row: u16,
    col: u16,
    offset_from_bottom: Option<u64>,
    sent_revision: u64,
    retries: u8,
    guard: LinkGuard,
    /// Mouse events of a click that waits for newer pane output before retrying.
    pub(super) parked: Option<Vec<MouseEvent>>,
    parked_at: std::time::Instant,
}

/// Cells of one pane row, read as tokens between blanks and box borders.
struct Row {
    cells: Vec<CellText>,
}

impl Row {
    fn read(surface: &PaneSurfaceFrame, rect: SurfaceRect, row: u16) -> Self {
        Self {
            cells: (0..rect.width)
                .filter_map(|col| cell_text(surface, rect, col, row))
                .collect(),
        }
    }

    fn is_border(&self, col: usize) -> bool {
        matches!(self.cells[col].symbol.as_str(), "│" | "┃" | "║")
    }

    fn is_blank(&self, col: usize) -> bool {
        self.cells[col].symbol.chars().all(char::is_whitespace)
            && !(col > 0 && self.cells[col - 1].symbol.width() == 2)
    }

    fn in_token(&self, col: usize) -> bool {
        !self.is_blank(col) && !self.is_border(col)
    }

    /// The columns between the box borders around `col`.
    fn segment(&self, col: usize) -> std::ops::Range<usize> {
        let col = col.min(self.cells.len());
        let start = (0..col)
            .rev()
            .find(|col| self.is_border(*col))
            .map_or(0, |col| col + 1);
        let end = (col..self.cells.len())
            .find(|col| self.is_border(*col))
            .unwrap_or(self.cells.len());
        start..end
    }

    fn token(&self, col: usize) -> Option<std::ops::Range<usize>> {
        if col >= self.cells.len() || !self.in_token(col) {
            return None;
        }
        let start = (0..col)
            .rev()
            .take_while(|col| self.in_token(*col))
            .last()
            .unwrap_or(col);
        let end = (col..self.cells.len())
            .take_while(|col| self.in_token(*col))
            .last()
            .unwrap_or(col);
        Some(start..end + 1)
    }

    fn text(&self, token: std::ops::Range<usize>) -> String {
        self.cells[token]
            .iter()
            .map(|cell| cell.symbol.as_str())
            .collect()
    }

    fn has_web_scheme(&self, token: std::ops::Range<usize>) -> bool {
        let text = self.text(token);
        text.contains("http://") || text.contains("https://")
    }

    /// A diff marker or line number in front of a row's content.
    fn is_gutter(&self, token: std::ops::Range<usize>) -> bool {
        self.text(token)
            .chars()
            .all(|c| c.is_ascii_digit() || c == '+' || c == '-')
    }

    /// Whether only blanks and gutter tokens precede `token` in its segment.
    fn starts_segment(&self, token: &std::ops::Range<usize>) -> bool {
        let mut col = self.segment(token.start).start;
        while col < token.start {
            match self.token(col) {
                Some(before) if self.is_gutter(before.clone()) => col = before.end,
                Some(_) => return false,
                None => col += 1,
            }
        }
        true
    }

    fn ends_segment(&self, token: &std::ops::Range<usize>) -> bool {
        (token.end..self.segment(token.start).end).all(|col| !self.in_token(col))
    }

    fn guard(&self, row: u16, token: std::ops::Range<usize>) -> Vec<(u16, u16, CellText)> {
        token
            .map(|col| (col as u16, row, self.cells[col].clone()))
            .collect()
    }
}

/// The cells of the link that `(col, row)` may be on: an OSC 8 web link, a token with a web
/// scheme, or a token that may continue one hard-broken on the rows above. `scrolled_past`
/// says rows above the pane's first one exist, out of the client's sight.
fn local_link(
    surface: &PaneSurfaceFrame,
    rect: SurfaceRect,
    col: u16,
    row: u16,
    scrolled_past: bool,
) -> Option<LinkGuard> {
    let current = Row::read(surface, rect, row);
    let col = usize::from(col);
    if let Some(uri) = current.cells.get(col).and_then(|cell| cell.uri.clone()) {
        crate::app::actions::safe_web_url(&uri)?;
        let same = |col: &usize| current.cells[*col].uri.as_ref() == Some(&uri);
        let start = (0..col).rev().take_while(same).last().unwrap_or(col);
        let end = (col..current.cells.len()).take_while(same).last()?;
        return Some(LinkGuard(current.guard(row, start..end + 1)));
    }
    let token = current.token(col)?;
    let mut guard = current.guard(row, token.clone());

    if !current.has_web_scheme(token.clone()) {
        let mut start = token.clone();
        let mut line = Row::read(surface, rect, row);
        let mut found = false;
        for above in (row.saturating_sub(LINK_ROWS_REACH)..row).rev() {
            if !line.starts_segment(&start) {
                break;
            }
            line = Row::read(surface, rect, above);
            let segment = line.segment(start.start);
            let Some(last) = segment
                .rev()
                .find(|col| line.in_token(*col))
                .and_then(|col| line.token(col))
            else {
                break;
            };
            guard.extend(line.guard(above, last.clone()));
            if line.has_web_scheme(last.clone()) {
                found = true;
                break;
            }
            start = last;
        }
        // The head may be scrolled off the top; only the server can tell.
        let head_may_be_above = scrolled_past
            && line.starts_segment(&start)
            && guard.iter().any(|(_, row, _)| *row == 0)
            && current
                .text(token.clone())
                .contains(['/', '?', '=', '&', '#', '%']);
        if !(found || head_may_be_above) {
            return None;
        }
    }

    // Rows that may carry the rest of the link are part of what was clicked.
    let mut line = current;
    let mut end = token;
    for below in row + 1..row.saturating_add(LINK_ROWS_REACH + 1).min(rect.height) {
        if !line.ends_segment(&end) {
            break;
        }
        let column = line.segment(end.start).start;
        line = Row::read(surface, rect, below);
        let mut segment = line.segment(column);
        let next = loop {
            let Some(token) = segment
                .find(|col| line.in_token(*col))
                .and_then(|col| line.token(col))
            else {
                break None;
            };
            if !line.is_gutter(token.clone()) {
                break Some(token);
            }
            segment.start = token.end;
        };
        // One cell is more likely a bullet or a spinner than the tail of a link.
        let Some(next) = next.filter(|next| next.len() > 1 && line.text(next.clone()).is_ascii())
        else {
            break;
        };
        guard.extend(line.guard(below, next.clone()));
        end = next;
    }
    Some(LinkGuard(guard))
}

impl ClientShellState {
    /// The link a click at `point` may be on, judged from the cells on screen.
    pub(super) fn link_click_candidate(&self, point: (u16, u16)) -> Option<LinkGuard> {
        let hit = self
            .hits
            .panes
            .iter()
            .find(|hit| contains(hit.inner_rect, point))?;
        let surface = self.pane_surface.as_ref()?;
        let pane = surface
            .panes
            .iter()
            .find(|pane| pane.pane_id == hit.pane_id)?;
        let (col, row) = (point.0 - hit.inner_rect.x, point.1 - hit.inner_rect.y);
        if let Some(regions) = self.hovered_link_regions(point) {
            return Some(LinkGuard(
                regions
                    .iter()
                    .flat_map(|region| {
                        (region.start_col..=region.end_col).map(move |col| (col, region.row))
                    })
                    .filter_map(|(col, row)| {
                        cell_text(surface, pane.inner_rect, col, row).map(|cell| (col, row, cell))
                    })
                    .collect(),
            ));
        }
        let scrolled_past = pane
            .scroll
            .is_some_and(|scroll| scroll.offset_from_bottom < scroll.max_offset_from_bottom);
        local_link(surface, pane.inner_rect, col, row, scrolled_past)
    }

    /// Whether the server takes link activations. Unknown method lists are assumed to.
    pub(super) fn link_activation_supported(&self) -> bool {
        self.endpoints
            .iter()
            .find(|endpoint| endpoint.endpoint_id == self.active_endpoint_id)
            .and_then(|endpoint| endpoint.methods.as_ref())
            .is_none_or(|methods| methods.iter().any(|method| method == "pane.link.activate"))
    }

    /// Asks the server to open the link under `down`.
    pub(super) fn activate_link(
        &mut self,
        hit: &PaneHit,
        down: MouseEvent,
        guard: Option<LinkGuard>,
        outcome: &mut ClientShellInput,
    ) {
        let click = LinkClick {
            request_id: None,
            pane_id: hit.pane_id.clone(),
            inner_rect: hit.inner_rect,
            viewport_row: down.row.saturating_sub(hit.inner_rect.y),
            col: down.column.saturating_sub(hit.inner_rect.x),
            offset_from_bottom: hit.scroll.map(|scroll| scroll.offset_from_bottom as u64),
            sent_revision: 0,
            retries: 0,
            guard: guard.unwrap_or(LinkGuard(Vec::new())),
            parked: None,
            parked_at: std::time::Instant::now(),
        };
        self.send_link_activation(click, vec![down], outcome);
    }

    fn link_click_pane(&self, click: &LinkClick) -> Option<&crate::protocol::PaneSurfacePane> {
        if !self.config.mouse_capture
            || self.mode != ClientShellMode::Terminal
            || self.overlay.is_some()
            || !self
                .hits
                .panes
                .iter()
                .any(|hit| hit.pane_id == click.pane_id && hit.inner_rect == click.inner_rect)
        {
            return None;
        }
        self.pane_surface
            .as_ref()?
            .panes
            .iter()
            .find(|pane| pane.pane_id == click.pane_id)
    }

    fn send_link_activation(
        &mut self,
        mut click: LinkClick,
        fallback_events: Vec<MouseEvent>,
        outcome: &mut ClientShellInput,
    ) {
        let content_revision = self
            .pane_surface
            .as_ref()
            .and_then(|surface| {
                surface
                    .panes
                    .iter()
                    .find(|pane| pane.pane_id == click.pane_id)
            })
            .map(|pane| pane.content_revision);
        let sent = outcome.actions.len();
        self.push_endpoint_method_with_kind(
            crate::api::schema::Method::PaneLinkActivate(PaneLinkActivateParams {
                pane_id: click.pane_id.clone(),
                viewport_row: click.viewport_row,
                col: click.col,
                content_revision,
                offset_from_bottom: click.offset_from_bottom,
            }),
            PendingEndpointKind::PaneLinkActivate {
                pane_id: click.pane_id.clone(),
                inner_rect: click.inner_rect,
                fallback_events,
            },
            outcome,
        );
        click.sent_revision = content_revision.unwrap_or_default();
        click.request_id = outcome.actions[sent..]
            .iter()
            .find_map(|action| match action {
                ClientShellAction::Endpoint { request, .. } => Some(request.id.clone()),
                _ => None,
            });
        click.parked = None;
        self.link_click = click.request_id.is_some().then_some(click);
    }

    fn give_up_link_click(&mut self, events: &[MouseEvent]) {
        self.url_click_consumes_until_up = !events
            .iter()
            .any(|event| event.kind == MouseEventKind::Up(MouseButton::Left));
        self.push_endpoint_notice(
            ClientEndpointNoticeKind::Rejected,
            "link_click",
            "Link not opened",
            "The pane changed under the pointer. Click again.",
        );
    }

    /// Takes over a click whose activation lost a race with new output. Returns the events
    /// back when it cannot, so the caller handles the error as before.
    pub(super) fn retry_stale_link_click(
        &mut self,
        mut click: LinkClick,
        events: Vec<MouseEvent>,
        outcome: &mut ClientShellInput,
    ) -> Result<(), Vec<MouseEvent>> {
        if click.guard.0.is_empty() {
            return Err(events);
        }
        let Some(pane) = self.link_click_pane(&click) else {
            return Err(events);
        };
        let revision = pane.content_revision;
        if click.retries >= LINK_CLICK_RETRIES {
            self.give_up_link_click(&events);
            outcome.repaint = true;
            return Ok(());
        }
        click.parked = Some(events);
        click.parked_at = std::time::Instant::now();
        click.request_id = None;
        self.link_click = Some(click);
        if revision
            > self
                .link_click
                .as_ref()
                .map_or(0, |click| click.sent_revision)
        {
            self.resume_link_click(outcome);
        }
        Ok(())
    }

    /// Sends a waiting link click again once newer pane output has arrived.
    pub(crate) fn retry_link_click(&mut self) -> ClientShellInput {
        let mut outcome = ClientShellInput::default();
        self.resume_link_click(&mut outcome);
        outcome
    }

    fn resume_link_click(&mut self, outcome: &mut ClientShellInput) {
        let Some(mut click) = self.link_click.take_if(|click| click.parked.is_some()) else {
            return;
        };
        if click.parked_at.elapsed() > LINK_CLICK_PARK_LIMIT {
            return;
        }
        let Some(pane) = self.link_click_pane(&click) else {
            return;
        };
        if pane.content_revision <= click.sent_revision || !pane.content_revision.is_multiple_of(2)
        {
            self.link_click = Some(click);
            return;
        }
        let same = pane.scroll.map(|scroll| scroll.offset_from_bottom) == click.offset_from_bottom
            && self
                .pane_surface
                .as_ref()
                .is_some_and(|surface| click.guard.unchanged(surface, pane.inner_rect));
        let events = click.parked.take().unwrap_or_default();
        if !same {
            self.give_up_link_click(&events);
            outcome.repaint = true;
            return;
        }
        click.retries += 1;
        self.send_link_activation(click, events, outcome);
    }

    /// Opens a held URL when the button comes up in place, or hands the press back to the pane
    /// when it turns into a drag. True when the event is used up.
    pub(super) fn resolve_held_link(
        &mut self,
        mouse: MouseEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
            self.link_open_on_release = None;
            return false;
        }
        if !matches!(
            mouse.kind,
            MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left)
        ) {
            return false;
        }
        let Some((url, mut events)) = self.link_open_on_release.take() else {
            return false;
        };
        let moved = events
            .first()
            .is_some_and(|down| (down.column, down.row) != (mouse.column, mouse.row));
        if mouse.kind == MouseEventKind::Up(MouseButton::Left) {
            outcome.actions.push(ClientShellAction::OpenSafeWebUrl(url));
        } else if moved {
            events.push(mouse);
            self.replaying_url_click = true;
            for event in events {
                self.handle_mouse(event, outcome);
            }
            self.replaying_url_click = false;
        } else {
            self.link_open_on_release = Some((url, events));
        }
        true
    }

    /// The system opener failed; say why where the user is looking.
    pub(crate) fn link_open_failed(&mut self, reason: &str) -> bool {
        self.push_endpoint_notice(
            ClientEndpointNoticeKind::Rejected,
            "link_open",
            "Could not open link",
            reason.to_owned(),
        )
    }
}
