//! The preview's screen: scrolling text with search, or one image drawn with the Kitty
//! graphics protocol.

use std::io::{self, Write as _};
use std::path::Path;

use base64::Engine as _;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseEventKind,
};
use crossterm::execute;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::load::{sanitize, Body, Document};

const WHEEL_LINES: usize = 3;
/// Cell size assumed when the terminal does not report pixels.
const FALLBACK_CELL: (u32, u32) = (8, 16);
/// Base64 bytes per Kitty graphics chunk.
const CHUNK: usize = 4096;

struct View {
    name: String,
    summary: String,
    body: Body,
    local: bool,
    openable: bool,
    top: usize,
    left: usize,
    /// The line asked for, marked in the gutter.
    target: Option<usize>,
    /// Text of the search being typed.
    typing: Option<String>,
    query: String,
    message: String,
    /// Rows the body had at the last draw.
    height: usize,
}

impl View {
    fn lines(&self) -> &[String] {
        match &self.body {
            Body::Text { lines, .. } => lines,
            _ => &[],
        }
    }

    fn scroll_to(&mut self, line: usize) {
        let last = self.lines().len().saturating_sub(self.height.max(1));
        self.top = line.min(last);
    }

    fn scroll_by(&mut self, delta: isize) {
        self.scroll_to(self.top.saturating_add_signed(delta));
    }

    /// Moves to the next line holding the query, starting at `from` and wrapping.
    fn search(&mut self, from: usize, backwards: bool) {
        let needle = self.query.to_lowercase();
        let count = self.lines().len();
        if needle.is_empty() || count == 0 {
            return;
        }
        let found = (0..count)
            .map(|step| {
                if backwards {
                    (from + count - step) % count
                } else {
                    (from + step) % count
                }
            })
            .find(|&line| self.lines()[line].to_lowercase().contains(&needle));
        match found {
            Some(line) => {
                self.target = Some(line);
                self.scroll_to(line.saturating_sub(self.height / 3));
                self.message.clear();
            }
            None => self.message = format!("not found: {}", self.query),
        }
    }

    /// Returns false to close.
    fn key(&mut self, key: KeyEvent, path: &Path) -> bool {
        if let Some(typed) = self.typing.as_mut() {
            match key.code {
                KeyCode::Esc => self.typing = None,
                KeyCode::Enter => {
                    self.query = self.typing.take().unwrap_or_default();
                    self.search(self.top, false);
                }
                KeyCode::Backspace => {
                    typed.pop();
                }
                KeyCode::Char(c) => typed.push(c),
                _ => {}
            }
            return true;
        }
        let page = self.height.saturating_sub(1).max(1) as isize;
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return false,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return false,
            KeyCode::Down | KeyCode::Char('j') => self.scroll_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll_by(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll_by(page),
            KeyCode::PageUp => self.scroll_by(-page),
            KeyCode::Home | KeyCode::Char('g') => self.scroll_to(0),
            KeyCode::End | KeyCode::Char('G') => self.scroll_to(usize::MAX),
            KeyCode::Left | KeyCode::Char('h') => self.left = self.left.saturating_sub(8),
            KeyCode::Right | KeyCode::Char('l') => self.left += 8,
            KeyCode::Char('/') if !self.lines().is_empty() => self.typing = Some(String::new()),
            KeyCode::Char('n') => self.search(self.target.map_or(self.top, |l| l + 1), false),
            KeyCode::Char('N') => {
                let count = self.lines().len().max(1);
                self.search((self.target.unwrap_or(self.top) + count - 1) % count, true);
            }
            KeyCode::Char('r') if self.local => {
                self.message = match crate::platform::reveal_path(path) {
                    Ok(_) => "shown in the file manager".into(),
                    Err(err) => format!("could not show it: {}", err.kind()),
                };
            }
            KeyCode::Char('o') if self.openable => {
                // Judged again: the file may have changed since it was loaded.
                self.message = if !crate::path_open::safe_to_open(path) {
                    "not opened: it may run".into()
                } else {
                    match path.to_str().map(crate::platform::open_url) {
                        Some(Ok(_)) => "opened with the default app".into(),
                        _ => "could not open it".into(),
                    }
                };
            }
            _ => {}
        }
        true
    }
}

fn markdown_style(line: &str, in_code: bool) -> Style {
    let trimmed = line.trim_start();
    if in_code || trimmed.starts_with("```") {
        Style::default().fg(Color::Green)
    } else if trimmed.starts_with('#') {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else if trimmed.starts_with('>') {
        Style::default().add_modifier(Modifier::ITALIC | Modifier::DIM)
    } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default()
    }
}

/// `line` without its first `left` characters, cut to `width`, with matches reversed.
fn visible_spans(
    line: &str,
    left: usize,
    width: usize,
    query: &str,
    style: Style,
) -> Vec<Span<'static>> {
    let shown: String = line.chars().skip(left).take(width).collect();
    let needle = query.to_lowercase();
    let lower = shown.to_lowercase();
    // Lowercasing can change byte lengths; highlight only when offsets still agree.
    if needle.is_empty() || lower.len() != shown.len() {
        return vec![Span::styled(shown, style)];
    }
    let mut spans = Vec::new();
    let mut done = 0;
    for (start, found) in lower.match_indices(&needle) {
        let end = start + found.len();
        let (Some(before), Some(hit)) = (shown.get(done..start), shown.get(start..end)) else {
            break;
        };
        spans.push(Span::styled(before.to_owned(), style));
        spans.push(Span::styled(
            hit.to_owned(),
            style.add_modifier(Modifier::REVERSED),
        ));
        done = end;
    }
    spans.push(Span::styled(
        shown.get(done..).unwrap_or_default().to_owned(),
        style,
    ));
    spans
}

/// Where the image goes: everything between the header and the footer.
fn body_area(area: Rect) -> Rect {
    Rect::new(
        area.x,
        area.y + 1.min(area.height),
        area.width,
        area.height.saturating_sub(2),
    )
}

fn draw(frame: &mut Frame<'_>, view: &mut View) {
    let area = frame.area();
    let body = body_area(area);
    view.height = usize::from(body.height);
    let header = Line::from(vec![
        Span::styled(
            view.name.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", view.summary),
            Style::default().add_modifier(Modifier::DIM),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(header),
        Rect::new(area.x, area.y, area.width, 1.min(area.height)),
    );
    match &view.body {
        Body::Text { lines, markdown } => {
            let digits = lines.len().max(1).to_string().len();
            let width = usize::from(body.width).saturating_sub(digits + 2);
            // Whether a fence is open above the first shown line.
            let mut in_code = *markdown
                && lines[..view.top.min(lines.len())]
                    .iter()
                    .filter(|line| line.trim_start().starts_with("```"))
                    .count()
                    % 2
                    == 1;
            let rows: Vec<Line> = lines
                .iter()
                .enumerate()
                .skip(view.top)
                .take(view.height)
                .map(|(index, line)| {
                    let style = if *markdown {
                        markdown_style(line, in_code)
                    } else {
                        Style::default()
                    };
                    if *markdown && line.trim_start().starts_with("```") {
                        in_code = !in_code;
                    }
                    let gutter = if view.target == Some(index) {
                        Style::default().fg(Color::Black).bg(Color::Yellow)
                    } else {
                        Style::default().add_modifier(Modifier::DIM)
                    };
                    let mut spans = vec![
                        Span::styled(format!("{:>digits$}", index + 1), gutter),
                        Span::raw("  "),
                    ];
                    spans.extend(visible_spans(line, view.left, width, &view.query, style));
                    Line::from(spans)
                })
                .collect();
            frame.render_widget(Paragraph::new(rows), body);
        }
        Body::Note(note) => {
            frame.render_widget(
                Paragraph::new(note.clone()).wrap(ratatui::widgets::Wrap { trim: false }),
                body,
            );
        }
        Body::Image(_) => {}
    }
    let footer = match &view.typing {
        Some(typed) => format!("/{typed}"),
        None => {
            let mut hints = vec!["q close"];
            if !view.lines().is_empty() {
                hints.push("/ search");
            }
            if view.local {
                hints.push("r show in file manager");
            }
            if view.openable {
                hints.push("o open");
            }
            let mut footer = hints.join("   ");
            if !view.message.is_empty() {
                footer = format!("{}   {footer}", view.message);
            }
            footer
        }
    };
    if area.height > 1 {
        frame.render_widget(
            Paragraph::new(footer).style(Style::default().add_modifier(Modifier::DIM)),
            Rect::new(area.x, area.y + area.height - 1, area.width, 1),
        );
    }
}

/// The pixel size of one cell.
fn cell_size() -> (u32, u32) {
    crossterm::terminal::window_size()
        .ok()
        .filter(|size| size.columns > 0 && size.rows > 0)
        .map(|size| {
            (
                u32::from(size.width / size.columns),
                u32::from(size.height / size.rows),
            )
        })
        .filter(|(width, height)| *width > 0 && *height > 0)
        .unwrap_or(FALLBACK_CELL)
}

/// The image scaled down to fit `area` (never up), and the cells it then covers.
fn fit(width: u32, height: u32, area: (u16, u16), cell: (u32, u32)) -> (u32, u32, u16, u16) {
    let room = (u32::from(area.0) * cell.0, u32::from(area.1) * cell.1);
    let scale = (f64::from(room.0) / f64::from(width.max(1)))
        .min(f64::from(room.1) / f64::from(height.max(1)))
        .min(1.0);
    let scaled = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    let (width, height) = (scaled(width), scaled(height));
    let cells = |pixels: u32, size: u32, most: u16| {
        u16::try_from(pixels.div_ceil(size))
            .unwrap_or(most)
            .min(most)
            .max(1)
    };
    (
        width,
        height,
        cells(width, cell.0, area.0),
        cells(height, cell.1, area.1),
    )
}

/// Draws `image` at the top left of `area`, replacing any picture drawn before.
fn draw_image(out: &mut impl io::Write, image: &image::RgbaImage, area: Rect) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=A,q=2\x1b\\")?;
    if area.width == 0 || area.height == 0 {
        return out.flush();
    }
    let (width, height, columns, rows) = fit(
        image.width(),
        image.height(),
        (area.width, area.height),
        cell_size(),
    );
    let scaled = image::imageops::thumbnail(image, width, height);
    let mut png = Vec::new();
    scaled
        .write_to(&mut io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    write!(out, "\x1b[{};{}H", area.y + 1, area.x + 1)?;
    let chunks: Vec<&[u8]> = data.as_bytes().chunks(CHUNK).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        let more = u8::from(index + 1 < chunks.len());
        if index == 0 {
            write!(
                out,
                "\x1b_Ga=T,f=100,c={columns},r={rows},C=1,q=2,m={more};"
            )?;
        } else {
            write!(out, "\x1b_Gm={more},q=2;")?;
        }
        out.write_all(chunk)?;
        write!(out, "\x1b\\")?;
    }
    out.flush()
}

pub(super) fn show(
    path: &Path,
    document: Document,
    line: Option<u32>,
    local: bool,
) -> io::Result<()> {
    let name = sanitize(&path.display().to_string());
    let target = line.map(|line| (line.max(1) - 1) as usize);
    let mut view = View {
        name,
        summary: document.summary,
        body: document.body,
        local: local && path.exists(),
        openable: local && crate::path_open::safe_to_open(path),
        top: 0,
        left: 0,
        target,
        typing: None,
        query: String::new(),
        message: String::new(),
        height: 0,
    };
    let mut terminal = ratatui::try_init()?;
    execute!(io::stdout(), EnableMouseCapture)?;
    let result = run(&mut terminal, &mut view, path);
    if matches!(view.body, Body::Image(_)) {
        let mut out = io::stdout();
        let _ = write!(out, "\x1b_Ga=d,d=A,q=2\x1b\\");
    }
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, view: &mut View, path: &Path) -> io::Result<()> {
    // Centre the asked-for line once the height is known.
    let size = terminal.size()?;
    view.height = usize::from(size.height.saturating_sub(2));
    if let Some(target) = view.target {
        view.scroll_to(target.saturating_sub(view.height / 3));
    }
    let mut image_stale = true;
    loop {
        terminal.draw(|frame| draw(frame, view))?;
        if image_stale {
            if let Body::Image(image) = &view.body {
                let size = terminal.size()?;
                let area = body_area(Rect::new(0, 0, size.width, size.height));
                draw_image(&mut io::stdout().lock(), image, area)?;
            }
            image_stale = false;
        }
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if !view.key(key, path) {
                    return Ok(());
                }
            }
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollDown => view.scroll_by(WHEEL_LINES as isize),
                MouseEventKind::ScrollUp => view.scroll_by(-(WHEEL_LINES as isize)),
                _ => {}
            },
            Event::Resize(..) => image_stale = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_shrink_to_fit_and_never_grow() {
        assert_eq!(fit(1600, 800, (80, 40), (10, 20)), (800, 400, 80, 20));
        assert_eq!(fit(16, 16, (80, 40), (8, 16)), (16, 16, 2, 1));
    }

    #[test]
    fn matches_are_reversed_in_the_visible_part() {
        let spans = visible_spans("abc Foo def", 4, 20, "foo", Style::default());
        let reversed: Vec<_> = spans
            .iter()
            .filter(|span| span.style.add_modifier.contains(Modifier::REVERSED))
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(reversed, ["Foo"]);
    }
}
