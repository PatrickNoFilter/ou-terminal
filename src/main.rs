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
use term::{Cell, Terminal};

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

struct OuTerminal {
    palette: Palette,
    was_focused: bool,
    term: Terminal,
    pty: Option<Pty>,
    font_size: f32,
    scroll: usize,
    last_grid: (usize, usize),
    title: String,
    exited: bool,
}

impl OuTerminal {
    fn new(cc: &eframe::CreationContext) -> Self {
        let palette = Palette::detect();
        palette.apply(&cc.egui_ctx);
        let (cols, rows) = (100usize, 30usize);
        let mut app = Self {
            palette,
            was_focused: true,
            term: Terminal::new(cols, rows),
            pty: spawn_pty(cols, rows),
            font_size: 14.0,
            scroll: 0,
            last_grid: (cols, rows),
            title: "OU Terminal".to_string(),
            exited: false,
        };
        if app.pty.is_none() {
            app.term.process(
                b"\x1b[31mCannot start a shell (PTY unavailable).\x1b[0m\r\n",
            );
            app.exited = true;
        }
        app
    }

    fn restart(&mut self) {
        self.term = Terminal::new(self.last_grid.0, self.last_grid.1);
        self.pty = spawn_pty(self.last_grid.0, self.last_grid.1);
        self.exited = self.pty.is_none();
        self.scroll = 0;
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

    fn handle_input(&mut self, ctx: &egui::Context, focused: bool) {
        if !focused {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        let app_cursor = self.term.grid.app_cursor;
        let bracketed = self.term.grid.bracketed_paste;
        let mut data: Vec<u8> = Vec::new();
        for event in events {
            match event {
                egui::Event::Text(text) => data.extend_from_slice(text.as_bytes()),
                egui::Event::Paste(text) => {
                    if bracketed {
                        data.extend_from_slice(b"\x1b[200~");
                    }
                    data.extend_from_slice(text.as_bytes());
                    if bracketed {
                        data.extend_from_slice(b"\x1b[201~");
                    }
                }
                egui::Event::Key {
                    key,
                    physical_key: _,
                    pressed: true,
                    repeat: _,
                    modifiers,
                } => {
                    if let Some(bytes) = key_bytes(key, modifiers, app_cursor) {
                        data.extend_from_slice(&bytes);
                    }
                }
                _ => {}
            }
        }
        if !data.is_empty() {
            self.scroll = 0;
            if self.exited && self.pty.is_none() && data == b"\r" {
                self.restart();
            } else {
                self.send(&data);
            }
        }
    }

    fn draw_terminal(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, Sense::click());
        let font = FontId::monospace(self.font_size);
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

        // mouse wheel scrolls the history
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

        let ansi = self.palette.ansi();
        let default_fg = Color32::from_rgb(0xe4, 0xe9, 0xef);
        let left = response.rect.left();
        let top = response.rect.top();

        {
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
                // backgrounds
                for (col, cell) in line.iter().take(n).enumerate() {
                    if cell.is_continuation() {
                        continue;
                    }
                    let (fg, bg) = cell.resolved(&ansi, default_fg, TERM_BG);
                    if bg != TERM_BG {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(left + col as f32 * cw, y),
                                Vec2::new(cw, lh),
                            ),
                            CornerRadius::ZERO,
                            bg,
                        );
                    }
                    if cell.underline {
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
                // text runs (one draw call per colour change)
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
                    if cell.is_continuation() {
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
                    Stroke::new(1.5_f32, self.palette.leaf),
                    StrokeKind::Inside,
                );
            }
        }

        if response.clicked() || response.double_clicked() {
            response.request_focus();
        }
        self.handle_input(ui.ctx(), response.has_focus());
    }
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
        _ => return None,
    })
}

fn key_bytes(key: Key, mods: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    if mods.ctrl {
        if let Some(b) = ctrl_byte(key) {
            return Some(vec![b]);
        }
    }
    let seq: &str = match key {
        Key::Enter => "\r",
        Key::Backspace => "\x7f",
        Key::Tab if mods.shift => "\x1b[Z",
        Key::Tab => "\t",
        Key::Escape => "\x1b",
        Key::ArrowUp if app_cursor => "\x1bOA",
        Key::ArrowDown if app_cursor => "\x1bOB",
        Key::ArrowRight if app_cursor => "\x1bOC",
        Key::ArrowLeft if app_cursor => "\x1bOD",
        Key::ArrowUp => "\x1b[A",
        Key::ArrowDown => "\x1b[B",
        Key::ArrowRight => "\x1b[C",
        Key::ArrowLeft => "\x1b[D",
        Key::Home if app_cursor => "\x1bOH",
        Key::Home => "\x1b[H",
        Key::End if app_cursor => "\x1bOF",
        Key::End => "\x1b[F",
        Key::PageUp => "\x1b[5~",
        Key::PageDown => "\x1b[6~",
        Key::Insert => "\x1b[2~",
        Key::Delete => "\x1b[3~",
        Key::F1 => "\x1bOP",
        Key::F2 => "\x1bOQ",
        Key::F3 => "\x1bOR",
        Key::F4 => "\x1bOS",
        Key::F5 => "\x1b[15~",
        Key::F6 => "\x1b[17~",
        Key::F7 => "\x1b[18~",
        Key::F8 => "\x1b[19~",
        Key::F9 => "\x1b[20~",
        Key::F10 => "\x1b[21~",
        Key::F11 => "\x1b[23~",
        Key::F12 => "\x1b[24~",
        _ => return None,
    };
    Some(seq.as_bytes().to_vec())
}

impl eframe::App for OuTerminal {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.was_focused {
            self.palette = Palette::detect();
            self.palette.apply(ctx);
        }
        self.was_focused = focused;
        let got_data = self.pump_pty();
        if self.term.grid.title != self.title {
            self.title = self.term.grid.title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title.clone()));
        }

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("OU Terminal").strong());
                ui.separator();
                if ui.button("Clear").clicked() {
                    self.term.process(b"\x1b[H\x1b[2J\x1b[3J");
                    self.scroll = 0;
                }
                if ui
                    .button("Copy")
                    .on_hover_text("Copy the visible text")
                    .clicked()
                {
                    ui.ctx().copy_text(self.term.text());
                }
                ui.add(
                    egui::Slider::new(&mut self.font_size, 9.0..=28.0)
                        .text("font")
                        .fixed_decimals(0),
                );
                ui.separator();
                ui.label(format!("{} x {}", self.last_grid.0, self.last_grid.1));
                if self.scroll > 0 {
                    ui.separator();
                    ui.label(format!("history -{}", self.scroll));
                }
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                self.draw_terminal(ui);
            });

        if got_data {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.pty = None;
    }
}
