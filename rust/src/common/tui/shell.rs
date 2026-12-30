#![cfg(feature = "tui")]

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::{
    layout::{Margin, Rect},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageStep {
    pub(crate) up: isize,
    pub(crate) down: isize,
}

impl PageStep {
    pub(crate) fn bordered(area: Rect) -> Self {
        let rows = area.height.saturating_sub(2).max(1) as isize;
        Self {
            up: -rows,
            down: rows,
        }
    }

    // Lists move by logical items. Count full items that fit in each direction.
    pub(crate) fn items(
        height: u16,
        selected: usize,
        items: &[ratatui::widgets::ListItem<'_>],
    ) -> Self {
        let (before, after) = items.split_at(selected.min(items.len()));
        fn count(height: u16, sizes: impl Iterator<Item = usize>) -> isize {
            let mut left = usize::from(height);
            sizes
                .take_while(|size| {
                    let Some(remaining) = left.checked_sub(*size) else {
                        return false;
                    };
                    left = remaining;
                    true
                })
                .count()
                .max(1) as isize
        }
        Self {
            up: -count(height, before.iter().rev().map(|item| item.height())),
            down: count(height, after.iter().map(|item| item.height())),
        }
    }

    pub(crate) fn mapped(height: usize, selected: usize, rows: &[usize]) -> Self {
        let start = rows.partition_point(|index| *index < selected);
        let previous = rows.get(start.saturating_sub(height)).copied().unwrap_or(0);
        let next = rows
            .get(start.saturating_add(height))
            .or_else(|| rows.last())
            .copied()
            .unwrap_or(0);
        Self {
            up: -(selected.saturating_sub(previous).max(1) as isize),
            down: next.saturating_sub(selected).max(1) as isize,
        }
    }

    pub(crate) fn scroll_up(self, current: u16) -> u16 {
        current.saturating_sub(self.up.unsigned_abs() as u16)
    }

    pub(crate) fn scroll_down(self, current: u16, lines: usize) -> u16 {
        let last = u16::try_from(lines.saturating_sub(1)).unwrap_or(u16::MAX);
        current
            .saturating_add(self.down as u16)
            .min(last.max(current))
    }
}

impl Default for PageStep {
    fn default() -> Self {
        Self { up: -1, down: 1 }
    }
}

// Measure before applying borders or scroll offsets.
pub(crate) fn wrapped_detail<'a>(
    text: impl Into<ratatui::text::Text<'a>>,
    width: u16,
) -> (Paragraph<'a>, usize) {
    let paragraph = Paragraph::new(text).wrap(Wrap { trim: false });
    let rows = paragraph.line_count(width);
    (paragraph, rows)
}

#[derive(Default)]
pub(crate) struct DetailViewport {
    pub(crate) page: PageStep,
    pub(crate) rows: usize,
    pub(crate) max_scroll: u16,
}

impl DetailViewport {
    pub(crate) fn paragraph<'a>(
        &mut self,
        text: impl Into<ratatui::text::Text<'a>>,
        area: Rect,
        scroll: &mut u16,
    ) -> Paragraph<'a> {
        let (paragraph, rows) = wrapped_detail(text, area.width.saturating_sub(2));
        self.page = PageStep::bordered(area);
        self.rows = rows;
        self.max_scroll =
            u16::try_from(self.rows.saturating_sub(self.page.down as usize)).unwrap_or(u16::MAX);
        *scroll = (*scroll).min(self.max_scroll);
        paragraph.scroll((*scroll, 0))
    }

    pub(crate) fn advance(&self, current: u16, delta: isize) -> u16 {
        usize::from(current)
            .saturating_add_signed(delta)
            .min(usize::from(self.max_scroll)) as u16
    }
}

pub(crate) fn header_block(title: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(title.to_string())
        .border_style(Style::default().fg(Color::LightBlue))
}

pub(crate) fn footer_block() -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title("Status & Controls")
        .style(Style::default().bg(Color::Rgb(16, 22, 30)))
        .border_style(Style::default().fg(Color::LightBlue))
}

pub(crate) fn pane_block(title: &str, focused: bool, _accent: Color, bg: Color) -> Block<'static> {
    let accent = Color::LightCyan;
    let title_bg = if focused { accent } else { bg };
    let title_fg = if focused { Color::Black } else { Color::White };
    Block::default()
        .borders(Borders::ALL)
        .title(if focused {
            format!("▸ {title}")
        } else {
            title.to_string()
        })
        .style(Style::default().bg(bg))
        .border_style(Style::default().fg(if focused { accent } else { Color::Gray }))
        .title_style(
            Style::default()
                .fg(title_fg)
                .bg(title_bg)
                .add_modifier(Modifier::BOLD),
        )
}

pub(crate) fn selection_style(focused: bool) -> Style {
    if focused {
        Style::default()
            .fg(Color::White)
            .bg(Color::Rgb(26, 76, 105))
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray).bg(Color::Rgb(38, 46, 56))
    }
}

pub(crate) fn detail_line(label: &str, value: &str) -> Line<'static> {
    let label = label.trim_end();
    let pad = 20usize.saturating_sub(Span::raw(label).width()).max(1);
    Line::from(vec![
        Span::styled(
            format!("{label}{}", " ".repeat(pad)),
            Style::default().fg(Color::LightBlue),
        ),
        plain(value),
    ])
}

pub(crate) fn key_chip(label: &str, color: Color) -> Span<'static> {
    let color = match color {
        Color::Red | Color::LightRed => Color::Rgb(140, 43, 50),
        _ => Color::Rgb(48, 62, 79),
    };
    Span::styled(
        format!(" {label} "),
        Style::default()
            .fg(Color::White)
            .bg(color)
            .add_modifier(Modifier::BOLD),
    )
}

pub(crate) fn browser_panes(area: Rect, list_focused: bool, left_percent: u16) -> [Rect; 2] {
    if area.width < 90 {
        return if list_focused {
            [area, Rect::default()]
        } else {
            [Rect::default(), area]
        };
    }
    let left = (u32::from(area.width) * u32::from(left_percent.min(100)) / 100) as u16;
    [
        Rect::new(area.x, area.y, left, area.height),
        Rect::new(area.x + left, area.y, area.width - left, area.height),
    ]
}

pub(crate) fn fit_line(line: Line<'static>, width: usize) -> Line<'static> {
    if line.width() <= width {
        return line;
    }
    if width == 0 {
        return Line::default();
    }
    let mut remaining = width - 1;
    let mut spans = Vec::new();
    for span in line.spans {
        if span.width() <= remaining {
            remaining -= span.width();
            spans.push(span);
            continue;
        }
        let mut prefix = String::new();
        for part in span.styled_graphemes(Style::default()) {
            let cells = Span::raw(part.symbol).width();
            if cells > remaining {
                break;
            }
            prefix.push_str(part.symbol);
            remaining -= cells;
        }
        spans.push(Span::styled(prefix, span.style));
        break;
    }
    spans.push(muted("…"));
    Line::from(spans).style(line.style)
}

pub(crate) fn wrap_value(mut row: Line<'static>, value: &str, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut used = row.width();
    let mut chunk = String::new();
    for part in Span::raw(value).styled_graphemes(Style::default()) {
        let cells = Span::raw(part.symbol).width();
        if used + cells > width && used > 0 {
            row.spans.push(plain(std::mem::take(&mut chunk)));
            lines.push(std::mem::take(&mut row));
            used = 0;
        }
        chunk.push_str(part.symbol);
        used += cells;
    }
    row.spans.push(plain(chunk));
    lines.push(row);
    lines
}

pub(crate) fn browser_header(
    width: u16,
    title: &str,
    readonly: bool,
    summary: Line<'static>,
) -> Paragraph<'static> {
    let mut spans = vec![accent(format!(" {title}  "), Color::LightCyan)];
    if readonly {
        spans.push(accent("READ-ONLY  ", Color::Yellow));
    }
    spans.extend(summary.spans);
    Paragraph::new(fit_line(Line::from(spans), width.into()))
        .style(Style::default().bg(Color::Rgb(20, 32, 46)).fg(Color::White))
}

// Keep the first control (exit or cancel) intact. Other shortcuts are shown as complete pairs.
pub(crate) fn browser_footer(
    width: u16,
    controls: &[(&str, &str)],
    status: &str,
) -> Paragraph<'static> {
    let mut line = Line::default();
    if let Some(((key, action), rest)) = controls.split_first() {
        let exit = format!(" {key} {action} ");
        let free = usize::from(width).saturating_sub(Span::raw(&exit[..]).width());
        for &(key, text) in rest {
            let gap = if width < 90 { "" } else { " " };
            let label = format!(" {text}{gap}");
            if line.width() + Span::raw(key).width() + 2 + Span::raw(label.as_str()).width() <= free
            {
                line.spans.push(key_chip(
                    key,
                    if matches!(key, "d" | "y") {
                        Color::Red
                    } else {
                        Color::Gray
                    },
                ));
                line.spans.push(muted(label));
            }
        }
        line.spans
            .push(Span::raw(" ".repeat(free.saturating_sub(line.width()))));
        line.spans.push(accent(exit, Color::LightCyan));
    }
    Paragraph::new(vec![fit_line(status_line(status), width.into()), line])
        .style(Style::default().bg(Color::Rgb(16, 22, 30)))
}

pub(crate) fn render_search(frame: &mut ratatui::Frame, forward: bool, query: &str) {
    let mut body = frame.area();
    body.height = body.height.saturating_sub(2);
    if body.width < 4 || body.height < 3 {
        return;
    }
    let width = (body.width.saturating_mul(2) / 3)
        .clamp(40, 76)
        .min(body.width);
    let height = 4.min(body.height);
    let area = Rect::new(
        body.x + (body.width - width) / 2,
        body.y + (body.height - height) / 2,
        width,
        height,
    );
    // Leave the pane borders intact without showing cut-off fields beside the prompt.
    let strip = Rect::new(body.x + 1, area.y, body.width - 2, area.height);
    frame.render_widget(Clear, strip);
    let title = if forward { "Search /" } else { "Search ?" };
    let mut remaining = usize::from(area.width.saturating_sub(3));
    let mut start = query.len();
    for (index, ch) in query.char_indices().rev() {
        let cells = Span::raw(&query[index..index + ch.len_utf8()]).width();
        if cells > remaining {
            break;
        }
        remaining -= cells;
        start = index;
    }
    let input = Line::from(query[start..].to_string());
    let offset = input.width() as u16;
    let hint = if area.width >= 38 {
        "Enter search   Esc cancel   n repeat"
    } else {
        "Enter search  Esc cancel"
    };
    frame.render_widget(
        Paragraph::new(vec![input, Line::from(muted(hint))])
            .block(dialog_block(title, Color::LightCyan)),
        area,
    );
    frame.set_cursor_position(ratatui::layout::Position::new(
        area.x + 1 + offset,
        area.y + 1,
    ));
}

pub(crate) fn plain(value: impl Into<String>) -> Span<'static> {
    Span::styled(value.into(), Style::default().fg(Color::White))
}

pub(crate) fn muted(value: impl Into<String>) -> Span<'static> {
    Span::styled(value.into(), Style::default().fg(Color::Gray))
}

pub(crate) fn label(value: impl Into<String>) -> Span<'static> {
    Span::styled(
        value.into(),
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD),
    )
}

pub(crate) fn focus_label(value: impl Into<String>) -> Span<'static> {
    Span::styled(
        value.into(),
        Style::default()
            .fg(Color::Black)
            .bg(Color::Blue)
            .add_modifier(Modifier::BOLD),
    )
}

pub(crate) fn accent(value: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(
        value.into(),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

pub(crate) struct SummaryCell {
    label: String,
    value: String,
    color: Color,
}

pub(crate) fn summary_cell(
    label: impl Into<String>,
    value: impl Into<String>,
    color: Color,
) -> SummaryCell {
    SummaryCell {
        label: label.into(),
        value: value.into(),
        color,
    }
}

pub(crate) fn summary_line(items: &[SummaryCell]) -> Line<'static> {
    let cell_width = items
        .iter()
        .map(|item| item.label.chars().count() + item.value.chars().count() + 2)
        .max()
        .unwrap_or(0);
    let mut spans = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let used_width = item.label.chars().count() + item.value.chars().count() + 2;
        let trailing_padding = cell_width.saturating_sub(used_width);
        spans.push(label(format!("{} ", item.label)));
        spans.push(accent(item.value.clone(), item.color));
        if trailing_padding > 0 {
            spans.push(Span::raw(" ".repeat(trailing_padding)));
        }
    }
    Line::from(spans)
}

pub(crate) fn status_line(status: impl Into<String>) -> Line<'static> {
    let status = status.into();
    let color = match status.split([' ', ':']).next() {
        Some("Error" | "Failed" | "ERROR") => Color::LightRed,
        Some("Warning" | "WARN" | "WARNING") => Color::Yellow,
        _ => Color::Gray,
    };
    Line::from(Span::styled(status, Style::default().fg(color)))
}

pub(crate) fn control_line(items: &[(&str, Color, &str)]) -> Line<'static> {
    let key_width = items
        .iter()
        .map(|(key, _, _)| key.chars().count())
        .max()
        .unwrap_or(0);
    let body_width = items
        .iter()
        .map(|(_, _, text)| text.chars().count())
        .max()
        .unwrap_or(0);
    build_control_line(items, &vec![(key_width, body_width); items.len()])
}

pub(crate) fn control_grid(rows: &[Vec<(&str, Color, &str)>]) -> Vec<Line<'static>> {
    let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![(0usize, 0usize); column_count];
    for row in rows {
        for (index, (key, _, text)) in row.iter().enumerate() {
            widths[index].0 = widths[index].0.max(key.chars().count());
            widths[index].1 = widths[index].1.max(text.chars().count());
        }
    }
    rows.iter()
        .map(|row| build_control_line(row, &widths))
        .collect()
}

fn build_control_line(items: &[(&str, Color, &str)], widths: &[(usize, usize)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, (key, color, text)) in items.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let (key_width, body_width) = widths.get(index).copied().unwrap_or_default();
        let cell_width = key_width + body_width + 3;
        let padded_key = format!("{key:<key_width$}");
        let text_span = format!(" {:<body_width$}", text);
        let used_width = key_width + body_width + 3;
        let trailing_padding = cell_width.saturating_sub(used_width);
        spans.push(key_chip(&padded_key, *color));
        spans.push(plain(text_span));
        if trailing_padding > 0 {
            spans.push(Span::raw(" ".repeat(trailing_padding)));
        }
    }
    Line::from(spans)
}

pub(crate) fn build_header(title: &str, lines: Vec<Line<'static>>) -> Paragraph<'static> {
    Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(header_block(title))
}

pub(crate) fn build_footer_controls(lines: Vec<Line<'static>>) -> Paragraph<'static> {
    Paragraph::new(lines)
        .block(footer_block())
        .style(Style::default().bg(Color::Rgb(16, 22, 30)).fg(Color::White))
}

pub(crate) fn footer_height(control_line_count: usize) -> u16 {
    control_line_count
        .saturating_add(3)
        .max(4)
        .min(u16::MAX as usize) as u16
}

pub(crate) fn build_footer(
    mut lines: Vec<Line<'static>>,
    status: impl Into<String>,
) -> Paragraph<'static> {
    lines.push(status_line(status));
    build_footer_controls(lines)
}

pub(crate) fn centered_rect(area: Rect, width_percent: u16, height_percent: u16) -> Rect {
    let width = area.width.saturating_mul(width_percent).saturating_div(100);
    let height = area
        .height
        .saturating_mul(height_percent)
        .saturating_div(100);
    let width = width.max(32).min(area.width);
    let height = height.max(8).min(area.height);
    Rect {
        x: area.x + area.width.saturating_sub(width).saturating_div(2),
        y: area.y + area.height.saturating_sub(height).saturating_div(2),
        width,
        height,
    }
}

pub(crate) fn centered_fixed_rect(area: Rect, width_percent: u16, height: u16) -> Rect {
    let width = area
        .width
        .saturating_mul(width_percent)
        .saturating_div(100)
        .max(32)
        .min(area.width);
    let height = height.max(5).min(area.height);
    Rect {
        x: area.x + area.width.saturating_sub(width).saturating_div(2),
        y: area.y + area.height.saturating_sub(height).saturating_div(2),
        width,
        height,
    }
}

pub(crate) fn dialog_block(title: impl Into<String>, accent: Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(title.into())
        .style(Style::default().bg(Color::Rgb(16, 22, 30)))
        .border_style(Style::default().fg(accent))
        .title_style(
            Style::default()
                .fg(Color::White)
                .bg(Color::Rgb(24, 78, 140))
                .add_modifier(Modifier::BOLD),
        )
}

pub(crate) fn render_dialog_shell(
    frame: &mut ratatui::Frame,
    title: impl Into<String>,
    width_percent: u16,
    height: u16,
    accent: Color,
) -> Rect {
    let area = centered_fixed_rect(frame.area(), width_percent, height);
    frame.render_widget(Clear, area);
    frame.render_widget(dialog_block(title, accent), area);
    area.inner(Margin {
        horizontal: 1,
        vertical: 1,
    })
}

pub(crate) fn render_overlay(
    frame: &mut ratatui::Frame,
    title: &str,
    lines: Vec<Line<'static>>,
    accent: Color,
) {
    let area = centered_rect(frame.area(), 76, 48);
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .borders(Borders::ALL)
                .title(title.to_string())
                .style(Style::default().bg(Color::Rgb(18, 20, 26)))
                .border_style(Style::default().fg(accent))
                .title_style(
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
        ),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::{centered_fixed_rect, footer_height};

    #[test]
    fn detail_viewport_keeps_the_last_wrapped_page_visible_across_resizes() {
        use super::*;
        use ratatui::{buffer::Buffer, widgets::Widget};

        let mut viewport = DetailViewport::default();
        let area = Rect::new(0, 0, 6, 4);
        let text = "甲乙丙丁戊己庚辛壬癸";
        let mut scroll = u16::MAX;
        let mut buffer = Buffer::empty(area);
        viewport
            .paragraph(text, area, &mut scroll)
            .block(Block::bordered())
            .render(area, &mut buffer);
        assert_eq!(viewport.rows, 5);
        assert_eq!(viewport.advance(0, viewport.page.down), 2);
        assert_eq!(viewport.advance(2, viewport.page.down), 3);
        assert_eq!(scroll, 3);
        assert_eq!(buffer[(1, 1)].symbol(), "庚");
        assert_eq!(buffer[(3, 2)].symbol(), "癸");

        let _ = viewport.paragraph(text, Rect::new(0, 0, 12, 4), &mut scroll);
        assert_eq!(scroll, 0);
        assert_eq!(viewport.advance(0, 1), 0);
        let _ = viewport.paragraph("", Rect::default(), &mut scroll);
        assert_eq!(viewport.max_scroll, 0);
    }
    use ratatui::layout::Rect;

    #[test]
    fn paging_uses_inner_height_and_counts_wrapped_items() {
        use super::PageStep;
        use ratatui::widgets::ListItem;
        assert_eq!(
            PageStep::bordered(Rect::new(0, 0, 40, 1)),
            PageStep::default()
        );
        assert_eq!(PageStep::bordered(Rect::new(0, 0, 40, 20)).up, -18);
        let rows = ["a", "b", "c\nd", "e\nf", "g"].map(ListItem::new);
        assert_eq!(PageStep::items(3, 2, &rows), PageStep { up: -2, down: 1 });
        assert_eq!(PageStep::items(1, 3, &rows), PageStep::default());
        assert_eq!(PageStep::items(0, 10, &[]), PageStep::default());
        let page = PageStep::mapped(3, 2, &[0, 1, 2, 2, 2, 3, 4]);
        assert_eq!(page, PageStep { up: -2, down: 1 });
        assert_eq!(page.scroll_up(1), 0);
        assert_eq!(page.scroll_down(3, 4), 3);
        assert_eq!(page.scroll_down(0, 0), 0);
    }

    #[test]
    fn aligned_details_and_selection_do_not_depend_on_label_byte_length() {
        use super::*;
        for label in ["Org", "組織", "ID   "] {
            assert_eq!(detail_line(label, "值").width(), 22);
        }
        assert_ne!(selection_style(true).bg, selection_style(false).bg);
        assert_eq!(
            status_line("Error: denied").spans[0].style.fg,
            Some(Color::LightRed)
        );
        assert_eq!(
            status_line("Warning: partial").spans[0].style.fg,
            Some(Color::Yellow)
        );
    }

    #[test]
    fn compact_browser_keeps_focus_and_whole_shortcuts() {
        use super::*;
        let area = Rect::new(0, 0, 60, 18);
        assert_eq!(browser_panes(area, false, 42), [Rect::default(), area]);
        assert_eq!(fit_line(Line::from("台北abc"), 5).to_string(), "台北…");
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 18)).unwrap();
        terminal
            .draw(|f| {
                f.render_widget(pane_block("List", true, Color::Cyan, Color::Reset), area);
                f.render_widget(Paragraph::new("Dashboard"), Rect::new(1, 6, 9, 1));
                f.render_widget(
                    browser_footer(
                        60,
                        &[
                            ("Esc/q", "exit"),
                            ("Tab", "pane"),
                            (
                                "Shift+Tab",
                                "a very long label that cannot fit in this space",
                            ),
                        ],
                        "ready",
                    ),
                    Rect::new(0, 16, 60, 2),
                );
                render_search(f, true, &"測試".repeat(34));
            })
            .unwrap();
        let screen = terminal.backend().to_string();
        assert!(
            screen.contains("Esc/q exit")
                && screen.contains("ready")
                && screen.contains("Search /")
        );
        assert!(!screen.contains("Shift+"));
        assert!(!screen.contains("Dashboard"));
        for y in 6..10 {
            for x in [0, 59] {
                assert_eq!(terminal.backend().buffer()[(x, y)].symbol(), "│");
            }
        }
    }

    #[test]
    fn footer_height_accounts_for_status_line_and_borders() {
        assert_eq!(footer_height(0), 4);
        assert_eq!(footer_height(1), 4);
        assert_eq!(footer_height(3), 6);
    }

    #[test]
    fn centered_fixed_rect_places_dialog_in_middle() {
        let area = Rect::new(0, 0, 120, 40);
        let dialog = centered_fixed_rect(area, 50, 10);

        assert_eq!(dialog, Rect::new(30, 15, 60, 10));
    }
}
