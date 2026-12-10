//! OU Terminal - a small Rust terminal for OU Linux.
//!
//! The ANSI grid lives in `term.rs`, the PTY handling in `pty.rs`; this file
//! is the egui front-end: layout, rendering, keyboard input and the OU theme.

mod pty;
mod term;

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;
use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};
use ou_theme::Palette;
use pty::{Pty, PtyMsg};
use term::{Cell, MouseButton, MouseKind, Terminal};

const TERM_BG: Color32 = Color32::BLACK;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 640.0])
            .with_min_inner_size([480.0, 320.0])
            .with_title("OU Terminal"),
        ..Default::default()
    };
    eframe::run_native(
        "OU Terminal",
        options,
        Box::new(|cc| Ok(Box::new(OuTerminal::new(cc)))),
    )
}

fn spawn_pty(cols: usize, rows: usize) -> Option<Pty> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
    let cwd = std::env::var_os("HOME").map(PathBuf::from);
    match Pty::spawn(&shell, cwd.as_deref(), cols as u16, rows as u16) {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("ou-terminal: cannot start {shell}: {e}");
            None
        }
    }
}

#[derive(Clone, Copy)]
struct Selection {
    start: (usize, usize),
    end: (usize, usize),
}

struct Pane {
    term: Terminal,
    pty: Option<Pty>,
    scroll: usize,
    last_grid: (usize, usize),
    title: String,
    exited: bool,
    first_frame: bool,
    selection: Option<Selection>,
    selecting: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum TabAction {
    New,
    Close,
    CloseAt(usize),
    Next,
    Prev,
    Select(usize),
}

struct OuTerminal {
    palette: Palette,
    theme_watch: ou_theme::ThemeWatcher,
    panes: Vec<Pane>,
    active: usize,
    font_size: f32,
    tab_counter: usize,
    window_title: String,
}

impl Pane {
    fn new(cols: usize, rows: usize, number: usize) -> Self {
        let title = format!("Terminal {number}");
        let mut pane = Self {
            term: Terminal::new(cols, rows),
            pty: spawn_pty(cols, rows),
            scroll: 0,
            last_grid: (cols, rows),
            title: title.clone(),
            exited: false,
            first_frame: true,
            selection: None,
            selecting: false,
        };
        pane.term.grid.title = title;
        if pane.pty.is_none() {
            pane.term
                .process(b"\x1b[31mCannot start a shell (PTY unavailable).\x1b[0m\r\n");
            pane.exited = true;
        }
        pane
    }

    fn restart(&mut self) {
        self.term = Terminal::new(self.last_grid.0, self.last_grid.1);
        self.pty = spawn_pty(self.last_grid.0, self.last_grid.1);
        self.exited = self.pty.is_none();
        self.scroll = 0;
        self.term.grid.title = self.title.clone();
    }

    /// Drain PTY output into the grid. Returns true when something arrived.
    fn pump_pty(&mut self) -> bool {
        let mut got_data = false;
        let mut exited = false;
        if let Some(pty) = &self.pty {
            loop {
                match pty.try_recv() {
                    Some(PtyMsg::Data(data)) => {
                        self.term.process(&data);
                        got_data = true;
                    }
                    Some(PtyMsg::Exit) => {
                        exited = true;
                        break;
                    }
                    None => break,
                }
            }
        }
        if exited {
            self.pty = None;
            self.exited = true;
            self.term
                .process(b"\r\n\x1b[90m[process exited - press Enter to restart]\x1b[0m\r\n");
        }
        got_data
    }

    fn send(&mut self, data: &[u8]) {
        if let Some(pty) = &mut self.pty {
            pty.write(data);
        }
    }

    fn abs_pos(&self, col: usize, row: usize) -> (usize, usize) {
        let first = self.term.grid.history.len().saturating_sub(self.scroll);
        (first + row, col)
    }

    fn line_at(&self, index: usize) -> Option<&Vec<Cell>> {
        let history = &self.term.grid.history;
        if index < history.len() {
            history.get(index)
        } else {
            self.term.grid.cells.get(index - history.len())
        }
    }

    fn selection_range(&self) -> Option<((usize, usize), (usize, usize))> {
        let sel = self.selection?;
        Some(if sel.start <= sel.end {
            (sel.start, sel.end)
        } else {
            (sel.end, sel.start)
        })
    }

    fn selection_text(&self) -> String {
        let Some(((sline, scol), (eline, ecol))) = self.selection_range() else {
            return String::new();
        };
        let mut lines = Vec::new();
        for index in sline..=eline {
            let Some(line) = self.line_at(index) else {
                continue;
            };
            let start = if index == sline { scol } else { 0 };
            let end = if index == eline {
                (ecol + 1).min(line.len())
            } else {
                line.len()
            };
            let text: String = line
                .iter()
                .enumerate()
                .filter(|(col, cell)| *col >= start && *col < end && !cell.is_continuation())
                .map(|(_, cell)| cell.ch)
                .collect();
            lines.push(text.trim_end().to_string());
        }
        lines.join("\n")
    }

    fn word_at(&self, (line, col): (usize, usize)) -> Selection {
        let is_word =
            |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '@');
        let Some(cells) = self.line_at(line) else {
            return Selection {
                start: (line, col),
                end: (line, col),
            };
        };
        if cells.is_empty() {
            return Selection {
                start: (line, col),
                end: (line, col),
            };
        }
        let mut start = col.min(cells.len() - 1);
        let mut end = start;
        if !is_word(cells[start].ch) {
            return Selection {
                start: (line, start),
                end: (line, end),
            };
        }
        while start > 0 && is_word(cells[start - 1].ch) {
            start -= 1;
        }
        while end + 1 < cells.len() && is_word(cells[end + 1].ch) {
            end += 1;
        }
        Selection {
            start: (line, start),
            end: (line, end),
        }
    }

    fn handle_input(
        &mut self,
        ctx: &egui::Context,
        focused: bool,
        rect: Rect,
        cw: f32,
        lh: f32,
    ) -> Option<TabAction> {
        if !focused {
            return None;
        }
        let events = ctx.input(|i| i.events.clone());
        let app_cursor = self.term.grid.app_cursor;
        let bracketed = self.term.grid.bracketed_paste;
        let has_paste = events
            .iter()
            .any(|e| matches!(e, egui::Event::Paste(_)));
        let mut data: Vec<u8> = Vec::new();
        let mut suppress_text = false;
        let mut alt_prefix = false;
        let mut tab_action: Option<TabAction> = None;
        for event in events {
            match event {
                egui::Event::Text(text) => {
                    if alt_prefix {
                        alt_prefix = false;
                        data.push(0x1b);
                        data.extend_from_slice(text.as_bytes());
                    } else if suppress_text {
                        suppress_text = false;
                    } else {
                        data.extend_from_slice(text.as_bytes());
                    }
                }
                egui::Event::Paste(text) => {
                    if bracketed {
                        data.extend_from_slice(b"\x1b[200~");
                    }
                    data.extend_from_slice(text.as_bytes());
                    if bracketed {
                        data.extend_from_slice(b"\x1b[201~");
                    }
                }
                egui::Event::Copy => {
                    // egui turns Ctrl(+Shift)+C into Copy: copy only when Shift
                    // is held, otherwise it is the terminal's SIGINT.
                    if ctx.input(|i| i.modifiers.shift) {
                        let selected = self.selection_text();
                        ctx.copy_text(if selected.is_empty() {
                            self.term.text()
                        } else {
                            selected
                        });
                    } else {
                        data.push(0x03);
                    }
                }
                egui::Event::Cut => data.push(0x18),
                egui::Event::Key {
                    key,
                    physical_key: _,
                    pressed: true,
                    repeat: _,
                    modifiers,
                } => {
                    // Tab management shortcuts (Ctrl+Shift+T/W, Ctrl+Tab).
                    if modifiers.ctrl && modifiers.shift && key == Key::T {
                        tab_action = Some(TabAction::New);
                        suppress_text = true;
                        continue;
                    }
                    if modifiers.ctrl && modifiers.shift && key == Key::W {
                        tab_action = Some(TabAction::Close);
                        suppress_text = true;
                        continue;
                    }
                    if modifiers.ctrl && key == Key::Tab {
                        tab_action = Some(if modifiers.shift {
                            TabAction::Prev
                        } else {
                            TabAction::Next
                        });
                        continue;
                    }
                    // Ctrl+Shift+C copies the visible text, like a terminal.
                    if key == Key::C && modifiers.ctrl && modifiers.shift {
                        ctx.copy_text(self.term.text());
                        continue;
                    }
                    // Ctrl+V / Ctrl+Shift+V are delivered as a Paste event.
                    if key == Key::V && modifiers.ctrl && has_paste {
                        continue;
                    }
                    // Alt+<printable> becomes ESC <the real text>, so it
                    // works with readline word motions on every layout.
                    if modifiers.alt && !modifiers.ctrl && key_char(key).is_some() {
                        alt_prefix = true;
                        continue;
                    }
                    if let Some(bytes) = key_bytes(key, modifiers, app_cursor) {
                        data.extend_from_slice(&bytes);
                        if modifiers.ctrl && key_char(key).is_some() {
                            suppress_text = true;
                        }
                    }
                }
                egui::Event::PointerMoved(pos) => {
                    if rect.contains(pos) && self.selecting {
                        let (col, row) = cell_at(pos, rect, cw, lh, self.last_grid);
                        let at = self.abs_pos(col, row);
                        if let Some(sel) = &mut self.selection {
                            sel.end = at;
                        }
                        continue;
                    }
                    if rect.contains(pos) && self.term.grid.mouse_mode != 0 {
                        let mode = self.term.grid.mouse_mode;
                        let any_button = ctx.input(|i| i.pointer.any_down());
                        if mode == 1003 || (mode == 1002 && any_button) {
                            let button = held_button(ctx);
                            let (col, row) = cell_at(pos, rect, cw, lh, self.last_grid);
                            if let Some(bytes) = self.term.grid.encode_mouse(
                                MouseKind::Motion,
                                button,
                                col,
                                row,
                                false,
                                false,
                                false,
                            ) {
                                data.extend_from_slice(&bytes);
                            }
                        }
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } => {
                    if rect.contains(pos) {
                        let primary = button == egui::PointerButton::Primary;
                        let can_select =
                            primary && (self.term.grid.mouse_mode == 0 || modifiers.shift);
                        if can_select {
                            let (col, row) = cell_at(pos, rect, cw, lh, self.last_grid);
                            let at = self.abs_pos(col, row);
                            if pressed {
                                let double = ctx.input(|i| {
                                    i.pointer.button_double_clicked(egui::PointerButton::Primary)
                                });
                                if double {
                                    self.selection = Some(self.word_at(at));
                                    self.selecting = false;
                                } else {
                                    self.selection = Some(Selection { start: at, end: at });
                                    self.selecting = true;
                                }
                            } else {
                                self.selecting = false;
                            }
                            continue;
                        }
                        let b = match button {
                            egui::PointerButton::Primary => MouseButton::Left,
                            egui::PointerButton::Middle => MouseButton::Middle,
                            egui::PointerButton::Secondary => MouseButton::Right,
                            _ => continue,
                        };
                        let kind = if pressed {
                            MouseKind::Press
                        } else {
                            MouseKind::Release
                        };
                        let (col, row) = cell_at(pos, rect, cw, lh, self.last_grid);
                        if let Some(bytes) = self.term.grid.encode_mouse(
                            kind,
                            b,
                            col,
                            row,
                            modifiers.shift,
                            modifiers.alt,
                            modifiers.ctrl,
                        ) {
                            data.extend_from_slice(&bytes);
                        }
                    }
                }
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } => {
                    let hover = ctx.input(|i| i.pointer.hover_pos());
                    let over = hover.is_some_and(|p| rect.contains(p));
                    if over && self.term.grid.mouse_mode != 0 && delta.y != 0.0 {
                        let steps = match unit {
                            egui::MouseWheelUnit::Line => delta.y.abs().ceil() as i32,
                            egui::MouseWheelUnit::Point => (delta.y.abs() / 20.0).ceil() as i32,
                            egui::MouseWheelUnit::Page => 1,
                        };
                        let steps = steps.clamp(1, 5);
                        let b = if delta.y > 0.0 {
                            MouseButton::WheelUp
                        } else {
                            MouseButton::WheelDown
                        };
                        let (col, row) =
                            cell_at(hover.unwrap_or_default(), rect, cw, lh, self.last_grid);
                        for _ in 0..steps {
                            if let Some(bytes) = self.term.grid.encode_mouse(
                                MouseKind::Wheel,
                                b,
                                col,
                                row,
                                modifiers.shift,
                                modifiers.alt,
                                modifiers.ctrl,
                            ) {
                                data.extend_from_slice(&bytes);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if !data.is_empty() {
            self.scroll = 0;
            self.selection = None;
            self.selecting = false;
            if self.exited && self.pty.is_none() && data == b"\r" {
                self.restart();
            } else {
                self.send(&data);
            }
        }
        tab_action
    }

    fn draw_terminal(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        font_size: f32,
    ) -> Option<TabAction> {
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, Sense::click());
        let font = FontId::monospace(font_size);
        let (cw, lh) = ui.ctx().fonts(|f| {
            (
                f.glyph_width(&font, 'M').max(1.0),
                f.row_height(&font).max(1.0),
            )
        });
        let cols = ((size.x / cw).floor() as usize).max(2);
        let rows = ((size.y / lh).floor() as usize).max(2);
        if (cols, rows) != self.last_grid {
            self.term.resize(cols, rows);
            if let Some(pty) = &mut self.pty {
                pty.resize(cols, rows);
            }
            self.last_grid = (cols, rows);
        }

        painter.rect_filled(response.rect, CornerRadius::ZERO, TERM_BG);

        // mouse wheel scrolls the history, unless the running app wants the mouse
        if self.term.grid.mouse_mode == 0 {
            let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_delta != 0.0 {
                let lines = (scroll_delta / lh).round() as i32;
                let max = self.term.grid.history.len();
                if lines > 0 {
                    self.scroll = (self.scroll + lines as usize).min(max);
                } else {
                    self.scroll = self.scroll.saturating_sub((-lines) as usize);
                }
            }
        }

        let ansi = palette.ansi();
        let default_fg = Color32::from_rgb(0xe4, 0xe9, 0xef);
        let left = response.rect.left();
        let top = response.rect.top();

        {
            let selection = self.selection_range();
            let grid = &self.term.grid;
            let history_len = grid.history.len();
            let start = history_len.saturating_sub(self.scroll);
            let total = history_len + grid.cells.len();
            for row in 0..rows {
                let idx = start + row;
                if idx >= total {
                    break;
                }
                let line: &Vec<Cell> = if idx < history_len {
                    &grid.history[idx]
                } else {
                    &grid.cells[idx - history_len]
                };
                let y = top + row as f32 * lh;
                let n = cols.min(line.len());
                // backgrounds: one rect per run of equal colour (no seams)
                let mut col = 0;
                while col < n {
                    let cell = &line[col];
                    if cell.is_continuation() {
                        col += 1;
                        continue;
                    }
                    let (_, bg) = cell.resolved(&ansi, default_fg, TERM_BG);
                    let start = col;
                    col += 1;
                    while col < n {
                        let next = &line[col];
                        if next.is_continuation() {
                            col += 1;
                            continue;
                        }
                        let (_, next_bg) = next.resolved(&ansi, default_fg, TERM_BG);
                        if next_bg != bg {
                            break;
                        }
                        col += 1;
                    }
                    if bg != TERM_BG {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(left + start as f32 * cw, y),
                                Vec2::new((col - start) as f32 * cw, lh),
                            ),
                            CornerRadius::ZERO,
                            bg,
                        );
                    }
                }
                if let Some(((sline, scol), (eline, ecol))) = selection {
                    if idx >= sline && idx <= eline {
                        let start = if idx == sline { scol } else { 0 };
                        let end = if idx == eline { (ecol + 1).min(n) } else { n };
                        for col in start..end {
                            painter.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(left + col as f32 * cw, y),
                                    Vec2::new(cw, lh),
                                ),
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(90, 142, 213, 120),
                            );
                        }
                    }
                }
                // underlines are rare, draw them separately
                for (col, cell) in line.iter().take(n).enumerate() {
                    if cell.underline && !cell.is_continuation() {
                        let (fg, _) = cell.resolved(&ansi, default_fg, TERM_BG);
                        let uy = y + lh - 2.0;
                        painter.line_segment(
                            [
                                Pos2::new(left + col as f32 * cw, uy),
                                Pos2::new(left + (col + 1) as f32 * cw, uy),
                            ],
                            Stroke::new(1.0_f32, fg),
                        );
                    }
                }
                // text runs: real glyphs only, one draw call per colour change
                let mut run = String::new();
                let mut run_start = 0usize;
                let mut run_color = default_fg;
                let flush = |run: &mut String, run_start: usize, color: Color32| {
                    if run.is_empty() {
                        return;
                    }
                    painter.text(
                        Pos2::new(left + run_start as f32 * cw, y),
                        Align2::LEFT_TOP,
                        std::mem::take(run),
                        font.clone(),
                        color,
                    );
                };
                for (col, cell) in line.iter().take(n).enumerate() {
                    if cell.is_continuation() || cell.ch == ' ' {
                        flush(&mut run, run_start, run_color);
                        continue;
                    }
                    let (fg, _) = cell.resolved(&ansi, default_fg, TERM_BG);
                    if run.is_empty() {
                        run_start = col;
                        run_color = fg;
                    } else if fg != run_color {
                        flush(&mut run, run_start, run_color);
                        run_start = col;
                        run_color = fg;
                    }
                    run.push(cell.ch);
                }
                flush(&mut run, run_start, run_color);
            }

            if self.scroll == 0 && grid.cursor_visible {
                let r = Rect::from_min_size(
                    Pos2::new(
                        left + grid.cursor_col as f32 * cw,
                        top + grid.cursor_row as f32 * lh,
                    ),
                    Vec2::new(cw, lh),
                );
                painter.rect_stroke(
                    r,
                    CornerRadius::ZERO,
                    Stroke::new(1.5_f32, palette.leaf),
                    StrokeKind::Inside,
                );
            }
        }

        if self.first_frame {
            response.request_focus();
            self.first_frame = false;
        }
        if response.clicked() || response.double_clicked() {
            response.request_focus();
        }
        if response.has_focus() {
            // Keep arrows/tab/escape inside the terminal: otherwise egui moves
            // focus to the font slider and the running TUI stops receiving keys.
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        self.handle_input(ui.ctx(), response.has_focus(), response.rect, cw, lh)
    }}

impl OuTerminal {
    fn new(cc: &eframe::CreationContext) -> Self {
        let palette = Palette::detect();
        palette.apply(&cc.egui_ctx);
        Self {
            palette,
            theme_watch: ou_theme::ThemeWatcher::new(),
            panes: vec![Pane::new(100, 30, 1)],
            active: 0,
            font_size: 14.0,
            tab_counter: 1,
            window_title: "OU Terminal".to_string(),
        }
    }

    fn add_tab(&mut self) {
        self.tab_counter += 1;
        self.panes.push(Pane::new(100, 30, self.tab_counter));
        self.active = self.panes.len() - 1;
    }

    fn close_tab(&mut self, index: usize) {
        if self.panes.len() <= 1 || index >= self.panes.len() {
            return;
        }
        self.panes.remove(index);
        if self.active > index {
            self.active -= 1;
        }
        if self.active >= self.panes.len() {
            self.active = self.panes.len() - 1;
        }
        self.panes[self.active].first_frame = true;
    }

    fn select_tab(&mut self, index: usize) {
        if index < self.panes.len() && index != self.active {
            self.active = index;
            self.panes[self.active].first_frame = true;
        }
    }

    fn cycle_tab(&mut self, delta: isize) {
        let len = self.panes.len() as isize;
        if len <= 1 {
            return;
        }
        let next = (self.active as isize + delta).rem_euclid(len) as usize;
        self.select_tab(next);
    }

    fn apply_tab_action(&mut self, action: TabAction) {
        match action {
            TabAction::New => self.add_tab(),
            TabAction::Close => self.close_tab(self.active),
            TabAction::CloseAt(i) => self.close_tab(i),
            TabAction::Next => self.cycle_tab(1),
            TabAction::Prev => self.cycle_tab(-1),
            TabAction::Select(i) => self.select_tab(i),
        }
    }
}

impl eframe::App for OuTerminal {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(palette) = self.theme_watch.poll() {
            if palette.bg != self.palette.bg {
                self.palette = palette;
                self.palette.apply(ctx);
            }
        }

        let mut got_data = false;
        for pane in &mut self.panes {
            got_data |= pane.pump_pty();
            if pane.term.grid.title != pane.title {
                pane.title = pane.term.grid.title.clone();
            }
        }
        if self.panes[self.active].title != self.window_title {
            self.window_title = self.panes[self.active].title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title.clone()));
        }

        let mut tab_action: Option<TabAction> = None;
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let mut close: Option<usize> = None;
                for i in 0..self.panes.len() {
                    let title = short(&self.panes[i].title, 20);
                    if ui
                        .selectable_label(self.active == i, format!(" {title} "))
                        .clicked()
                    {
                        tab_action = Some(TabAction::Select(i));
                    }
                    if self.panes.len() > 1 && ui.small_button("×").clicked() {
                        close = Some(i);
                    }
                }
                if let Some(i) = close {
                    tab_action = Some(TabAction::CloseAt(i));
                }
                if ui
                    .small_button("+")
                    .on_hover_text("New tab (Ctrl+Shift+T)")
                    .clicked()
                {
                    tab_action = Some(TabAction::New);
                }
            });
            ui.horizontal(|ui| {
                let mut font_size = self.font_size;
                {
                    let pane = &mut self.panes[self.active];
                    if ui.button("Clear").clicked() {
                        pane.term.process(b"\x1b[H\x1b[2J\x1b[3J");
                        pane.scroll = 0;
                    }
                    if ui
                        .button("Copy")
                        .on_hover_text("Copy the visible text")
                        .clicked()
                    {
                        let selected = pane.selection_text();
                        ui.ctx().copy_text(if selected.is_empty() {
                            pane.term.text()
                        } else {
                            selected
                        });
                    }
                    ui.add(
                        egui::Slider::new(&mut font_size, 9.0..=28.0)
                            .text("font")
                            .fixed_decimals(0),
                    );
                    ui.separator();
                    ui.label(format!("{} x {}", pane.last_grid.0, pane.last_grid.1));
                    if pane.scroll > 0 {
                        ui.separator();
                        ui.label(format!("history -{}", pane.scroll));
                    }
                }
                self.font_size = font_size;
            });
        });

        let palette = self.palette;
        let font_size = self.font_size;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                if let Some(action) =
                    self.panes[self.active].draw_terminal(ui, &palette, font_size)
                {
                    tab_action = Some(action);
                }
            });

        if let Some(action) = tab_action {
            if matches!(action, TabAction::Close | TabAction::CloseAt(_)) && self.panes.len() == 1 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.apply_tab_action(action);
            }
        }

        if got_data {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for pane in &mut self.panes {
            pane.pty = None;
        }
    }
}

fn short(title: &str, max: usize) -> String {
    let count = title.chars().count();
    if count <= max {
        title.to_string()
    } else {
        let mut s: String = title.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn key_char(key: Key) -> Option<char> {
    Some(match key {
        Key::A => 'a',
        Key::B => 'b',
        Key::C => 'c',
        Key::D => 'd',
        Key::E => 'e',
        Key::F => 'f',
        Key::G => 'g',
        Key::H => 'h',
        Key::I => 'i',
        Key::J => 'j',
        Key::K => 'k',
        Key::L => 'l',
        Key::M => 'm',
        Key::N => 'n',
        Key::O => 'o',
        Key::P => 'p',
        Key::Q => 'q',
        Key::R => 'r',
        Key::S => 's',
        Key::T => 't',
        Key::U => 'u',
        Key::V => 'v',
        Key::W => 'w',
        Key::X => 'x',
        Key::Y => 'y',
        Key::Z => 'z',
        Key::Num0 => '0',
        Key::Num1 => '1',
        Key::Num2 => '2',
        Key::Num3 => '3',
        Key::Num4 => '4',
        Key::Num5 => '5',
        Key::Num6 => '6',
        Key::Num7 => '7',
        Key::Num8 => '8',
        Key::Num9 => '9',
        Key::Space => ' ',
        Key::Minus => '-',
        Key::Equals => '=',
        Key::Plus => '+',
        Key::Comma => ',',
        Key::Period => '.',
        Key::Slash => '/',
        Key::Backslash => '\\',
        Key::Semicolon => ';',
        Key::Quote => '\'',
        Key::OpenBracket => '[',
        Key::CloseBracket => ']',
        Key::Backtick => '`',
        _ => return None,
    })
}

fn ctrl_byte(key: Key) -> Option<u8> {
    Some(match key {
        Key::A => 0x01,
        Key::B => 0x02,
        Key::C => 0x03,
        Key::D => 0x04,
        Key::E => 0x05,
        Key::F => 0x06,
        Key::G => 0x07,
        Key::H => 0x08,
        Key::I => 0x09,
        Key::J => 0x0a,
        Key::K => 0x0b,
        Key::L => 0x0c,
        Key::M => 0x0d,
        Key::N => 0x0e,
        Key::O => 0x0f,
        Key::P => 0x10,
        Key::Q => 0x11,
        Key::R => 0x12,
        Key::S => 0x13,
        Key::T => 0x14,
        Key::U => 0x15,
        Key::V => 0x16,
        Key::W => 0x17,
        Key::X => 0x18,
        Key::Y => 0x19,
        Key::Z => 0x1a,
        Key::Space => 0x00,
        Key::Backspace => 0x08,
        Key::Enter => 0x0d,
        Key::Tab => 0x09,
        Key::OpenBracket => 0x1b,
        Key::Backslash => 0x1c,
        Key::CloseBracket => 0x1d,
        _ => return None,
    })
}

fn modifier_code(mods: Modifiers) -> u8 {
    1 + (mods.shift as u8) + ((mods.alt as u8) << 1) + ((mods.ctrl as u8) << 2)
}

fn key_bytes(key: Key, mods: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    if mods.alt && !mods.ctrl {
        if key == Key::Backspace {
            return Some(b"\x1b\x7f".to_vec());
        }
        if key == Key::Enter {
            return Some(b"\x1b\r".to_vec());
        }
    }
    if mods.ctrl {
        if let Some(b) = ctrl_byte(key) {
            return Some(vec![b]);
        }
    }
    let m = modifier_code(mods);
    let csi = |final_char: char, ss3: char| -> String {
        if m > 1 {
            format!("\x1b[1;{}{}", m, final_char)
        } else if app_cursor {
            format!("\x1bO{}", ss3)
        } else {
            format!("\x1b[{}", final_char)
        }
    };
    let tilde = |num: u8| -> String {
        if m > 1 {
            format!("\x1b[{};{}~", num, m)
        } else {
            format!("\x1b[{}~", num)
        }
    };
    let fkey = |ss3: char| -> String {
        if m > 1 {
            format!("\x1b[1;{}{}", m, ss3)
        } else {
            format!("\x1bO{}", ss3)
        }
    };
    let seq = match key {
        Key::Enter => "\r".to_string(),
        Key::Backspace => "\x7f".to_string(),
        Key::Tab if mods.shift => "\x1b[Z".to_string(),
        Key::Tab => "\t".to_string(),
        Key::Escape => "\x1b".to_string(),
        Key::ArrowUp => csi('A', 'A'),
        Key::ArrowDown => csi('B', 'B'),
        Key::ArrowRight => csi('C', 'C'),
        Key::ArrowLeft => csi('D', 'D'),
        Key::Home => csi('H', 'H'),
        Key::End => csi('F', 'F'),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::F1 => fkey('P'),
        Key::F2 => fkey('Q'),
        Key::F3 => fkey('R'),
        Key::F4 => fkey('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        _ => return None,
    };
    Some(seq.into_bytes())
}

fn cell_at(pos: Pos2, rect: Rect, cw: f32, lh: f32, grid: (usize, usize)) -> (usize, usize) {
    let col = ((pos.x - rect.left()) / cw).floor().max(0.0) as usize;
    let row = ((pos.y - rect.top()) / lh).floor().max(0.0) as usize;
    (
        col.min(grid.0.saturating_sub(1)),
        row.min(grid.1.saturating_sub(1)),
    )
}

fn held_button(ctx: &egui::Context) -> MouseButton {
    ctx.input(|i| {
        if i.pointer.button_down(egui::PointerButton::Primary) {
            MouseButton::Left
        } else if i.pointer.button_down(egui::PointerButton::Middle) {
            MouseButton::Middle
        } else if i.pointer.button_down(egui::PointerButton::Secondary) {
            MouseButton::Right
        } else {
            MouseButton::None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(key: Key, mods: Modifiers, app: bool) -> String {
        String::from_utf8(key_bytes(key, mods, app).expect("sequence")).unwrap()
    }

    #[test]
    fn plain_and_application_arrows() {
        assert_eq!(seq(Key::ArrowUp, Modifiers::NONE, false), "\x1b[A");
        assert_eq!(seq(Key::ArrowUp, Modifiers::NONE, true), "\x1bOA");
        assert_eq!(seq(Key::ArrowLeft, Modifiers::NONE, false), "\x1b[D");
        assert_eq!(seq(Key::ArrowLeft, Modifiers::NONE, true), "\x1bOD");
    }

    #[test]
    fn modified_arrows() {
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        let ctrl = Modifiers { ctrl: true, ..Modifiers::NONE };
        let alt = Modifiers { alt: true, ..Modifiers::NONE };
        assert_eq!(seq(Key::ArrowUp, shift, false), "\x1b[1;2A");
        assert_eq!(seq(Key::ArrowDown, ctrl, false), "\x1b[1;5B");
        assert_eq!(seq(Key::ArrowRight, alt, false), "\x1b[1;3C");
    }

    #[test]
    fn home_end_and_paging() {
        assert_eq!(seq(Key::Home, Modifiers::NONE, false), "\x1b[H");
        assert_eq!(seq(Key::Home, Modifiers::NONE, true), "\x1bOH");
        assert_eq!(seq(Key::End, Modifiers::NONE, false), "\x1b[F");
        assert_eq!(seq(Key::PageUp, Modifiers::NONE, false), "\x1b[5~");
        assert_eq!(seq(Key::Delete, Modifiers::NONE, false), "\x1b[3~");
    }

    #[test]
    fn function_keys() {
        assert_eq!(seq(Key::F1, Modifiers::NONE, false), "\x1bOP");
        assert_eq!(seq(Key::F4, Modifiers::NONE, false), "\x1bOS");
        assert_eq!(seq(Key::F5, Modifiers::NONE, false), "\x1b[15~");
        assert_eq!(seq(Key::F12, Modifiers::NONE, false), "\x1b[24~");
    }

    #[test]
    fn control_keys() {
        let ctrl = Modifiers { ctrl: true, ..Modifiers::NONE };
        assert_eq!(seq(Key::C, ctrl, false), "\x03");
        assert_eq!(seq(Key::D, ctrl, false), "\x04");
        assert_eq!(seq(Key::Z, ctrl, false), "\x1a");
        assert_eq!(seq(Key::Space, ctrl, false), "\x00");
        assert_eq!(seq(Key::OpenBracket, ctrl, false), "\x1b");
    }

    #[test]
    fn tab_variants() {
        assert_eq!(seq(Key::Tab, Modifiers::NONE, false), "\t");
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        assert_eq!(seq(Key::Tab, shift, false), "\x1b[Z");
    }

    #[test]
    fn alt_backspace_is_word_delete() {
        let alt = Modifiers { alt: true, ..Modifiers::NONE };
        assert_eq!(seq(Key::Backspace, alt, false), "\x1b\x7f");
    }
}

