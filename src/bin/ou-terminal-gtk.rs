//! GTK3 frontend for OU Terminal.
//!
//! Shares the terminal grid (`term.rs`) and PTY code (`pty.rs`) with the egui
//! app, but draws with cairo/Pango and uses native GTK widgets - so it follows
//! the deployed GTK theme exactly.
//!
//! Build:  cargo build --release --bin ou-terminal-gtk
//! Run:    ./target/release/ou-terminal-gtk

#![allow(dead_code)]

#[path = "../pty.rs"]
mod pty;
#[path = "../term.rs"]
mod term;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{
    gdk, glib, pango, Application, ApplicationWindow, Box as GtkBox, Button, DrawingArea,
    HeaderBar, Notebook, Orientation,
};

use pty::{Pty, PtyMsg};
use term::{Cell, MouseButton, MouseKind, Terminal, TermColor};

const FONT: &str = "Monospace 12";

/// OU ANSI palette (same colours as the egui frontend).
const ANSI: [(f64, f64, f64); 16] = [
    (0.165, 0.184, 0.227),
    (0.878, 0.424, 0.459),
    (0.373, 0.816, 0.541),
    (1.0, 0.784, 0.341),
    (0.353, 0.557, 0.835),
    (0.776, 0.471, 0.867),
    (0.337, 0.714, 0.761),
    (0.784, 0.804, 0.839),
    (0.353, 0.384, 0.435),
    (1.0, 0.482, 0.525),
    (0.475, 0.910, 0.643),
    (1.0, 0.839, 0.510),
    (0.478, 0.671, 0.922),
    (0.878, 0.600, 0.965),
    (0.443, 0.820, 0.867),
    (1.0, 1.0, 1.0),
];

const DEFAULT_FG: (f64, f64, f64) = (0.894, 0.914, 0.937);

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
    selection: Option<Selection>,
    selecting: bool,
    forward_mouse: bool,
}

fn spawn_pty(cols: usize, rows: usize) -> Option<Pty> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
    let cwd = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match Pty::spawn(&shell, cwd.as_deref(), cols as u16, rows as u16) {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("ou-terminal-gtk: cannot start {shell}: {e}");
            None
        }
    }
}

impl Pane {
    fn new(cols: usize, rows: usize) -> Self {
        Self {
            term: Terminal::new(cols, rows),
            pty: spawn_pty(cols, rows),
            scroll: 0,
            last_grid: (cols, rows),
            selection: None,
            selecting: false,
            forward_mouse: false,
        }
    }

    fn pump(&mut self) -> bool {
        let mut got = false;
        let mut exited = false;
        if let Some(pty) = &self.pty {
            loop {
                match pty.try_recv() {
                    Some(PtyMsg::Data(data)) => {
                        self.term.process(&data);
                        self.selection = None;
                        self.selecting = false;
                        got = true;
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
            self.term
                .process(b"\r\n\x1b[90m[process exited]\x1b[0m\r\n");
        }
        got
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        if (cols, rows) == self.last_grid {
            return;
        }
        self.last_grid = (cols, rows);
        self.term.resize(cols, rows);
        if let Some(pty) = &mut self.pty {
            pty.resize(cols, rows);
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
            return Selection { start: (line, col), end: (line, col) };
        };
        if cells.is_empty() {
            return Selection { start: (line, col), end: (line, col) };
        }
        let mut start = col.min(cells.len() - 1);
        let mut end = start;
        if !is_word(cells[start].ch) {
            return Selection { start: (line, start), end: (line, end) };
        }
        while start > 0 && is_word(cells[start - 1].ch) {
            start -= 1;
        }
        while end + 1 < cells.len() && is_word(cells[end + 1].ch) {
            end += 1;
        }
        Selection { start: (line, start), end: (line, end) }
    }
}

fn colors_of(cell: &Cell) -> ((f64, f64, f64), (f64, f64, f64)) {    let fg = color_of(cell.fg, cell.bold);
    let bg = color_of(cell.bg, false);
    if cell.inverse {
        (bg, fg)
    } else {
        (fg, bg)
    }
}

fn color_of(color: TermColor, bold: bool) -> (f64, f64, f64) {
    match color {
        TermColor::Default => DEFAULT_FG,
        TermColor::Rgb(r, g, b) => (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0),
        TermColor::Indexed(i) => {
            if bold && i < 8 {
                ANSI[(i + 8) as usize]
            } else if i < 16 {
                ANSI[i as usize]
            } else if i < 232 {
                let n = i - 16;
                let level = |x: u8| if x == 0 { 0.0 } else { (55 + x * 40) as f64 / 255.0 };
                (level((n / 36) % 6), level((n / 6) % 6), level(n % 6))
            } else {
                let v = (8 + (i - 232) * 10) as f64 / 255.0;
                (v, v, v)
            }
        }
    }
}

fn cell_at(x: f64, y: f64, cw: f64, ch: f64, grid: (usize, usize)) -> (usize, usize) {
    let col = ((x / cw).floor().max(0.0) as usize).min(grid.0.saturating_sub(1));
    let row = ((y / ch).floor().max(0.0) as usize).min(grid.1.saturating_sub(1));
    (col, row)
}

fn draw(pane: &mut Pane, area: &DrawingArea, cr: &gtk::cairo::Context) {
    let alloc = area.allocation();
    let (w, h) = (alloc.width() as f64, alloc.height() as f64);
    let font = pango::FontDescription::from_string(FONT);
    let probe = pango::Layout::new(&area.create_pango_context());
    probe.set_font_description(Some(&font));
    probe.set_text("M");
    let (cw, ch) = probe.pixel_size();
    let (cw, ch) = (cw.max(1) as f64, ch.max(1) as f64);
    let cols = ((w / cw).floor() as usize).max(2);
    let rows = ((h / ch).floor() as usize).max(2);
    pane.resize(cols, rows);

    cr.set_source_rgb(0.0, 0.0, 0.0);
    let _ = cr.paint();

    let selection = pane.selection_range();
    let grid = &pane.term.grid;
    let history_len = grid.history.len();
    let start = history_len.saturating_sub(pane.scroll);
    let total = history_len + grid.cells.len();

    for row in 0..rows {
        let index = start + row;
        if index >= total {
            break;
        }
        let line: &Vec<Cell> = if index < history_len {
            &grid.history[index]
        } else {
            &grid.cells[index - history_len]
        };
        let y = row as f64 * ch;
        let n = cols.min(line.len());

        // backgrounds
        let mut col = 0;
        while col < n {
            let cell = &line[col];
            if cell.is_continuation() {
                col += 1;
                continue;
            }
            let bgc = colors_of(cell).1;
            let bg_default = matches!(cell.bg, TermColor::Default) && !cell.inverse;
            let first = col;
            col += 1;
            while col < n {
                let next = &line[col];
                if next.is_continuation() {
                    col += 1;
                    continue;
                }
                if colors_of(next).1 != bgc {
                    break;
                }
                col += 1;
            }
            if !bg_default {
                cr.set_source_rgb(bgc.0, bgc.1, bgc.2);
                cr.rectangle(first as f64 * cw, y, (col - first) as f64 * cw, ch);
                let _ = cr.fill();
            }
        }

        // selection
        if let Some(((sline, scol), (eline, ecol))) = selection {
            if index >= sline && index <= eline {
                let s = if index == sline { scol } else { 0 };
                let e = if index == eline { (ecol + 1).min(n) } else { n };
                cr.set_source_rgba(0.353, 0.557, 0.835, 0.45);
                cr.rectangle(s as f64 * cw, y, (e - s) as f64 * cw, ch);
                let _ = cr.fill();
            }
        }

        // underlines
        for (col, cell) in line.iter().take(n).enumerate() {
            if cell.underline && !cell.is_continuation() && cell.ch != ' ' {
                let fg = color_of(cell.fg, cell.bold);
                cr.set_source_rgb(fg.0, fg.1, fg.2);
                cr.rectangle(col as f64 * cw, y + ch - 2.0, cw, 1.0);
                let _ = cr.fill();
            }
        }

        // text runs (skip spaces and continuations)
        let mut run = String::new();
        let mut run_start = 0usize;
        let mut run_color = DEFAULT_FG;
        let flush = |run: &mut String, run_start: usize, color: (f64, f64, f64)| {
            if run.is_empty() {
                return;
            }
            let layout = pango::Layout::new(&area.create_pango_context());
            layout.set_font_description(Some(&font));
            layout.set_text(&std::mem::take(run));
            cr.set_source_rgb(color.0, color.1, color.2);
            cr.move_to(run_start as f64 * cw, y);
            pangocairo::functions::show_layout(cr, &layout);
        };
        for (col, cell) in line.iter().take(n).enumerate() {
            if cell.is_continuation() || cell.ch == ' ' {
                flush(&mut run, run_start, run_color);
                continue;
            }
            let fg = colors_of(cell).0;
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

    // cursor
    if pane.scroll == 0 && grid.cursor_visible {
        cr.set_source_rgba(0.353, 0.557, 0.835, 0.85);
        cr.set_line_width(1.5);
        cr.rectangle(
            grid.cursor_col as f64 * cw + 0.75,
            grid.cursor_row as f64 * ch + 0.75,
            cw - 1.5,
            ch - 1.5,
        );
        let _ = cr.stroke();
    }
}

fn cell_metrics(area: &DrawingArea) -> (f64, f64) {
    let font = pango::FontDescription::from_string(FONT);
    let probe = pango::Layout::new(&area.create_pango_context());
    probe.set_font_description(Some(&font));
    probe.set_text("M");
    let (cw, ch) = probe.pixel_size();
    (cw.max(1) as f64, ch.max(1) as f64)
}

fn ctrl_byte(key: gdk::keys::Key) -> Option<u8> {
    use gdk::keys::constants as k;
    let c = key.to_unicode()?;
    let lower = c.to_ascii_lowercase();
    if lower.is_ascii_lowercase() {
        return Some(lower as u8 - b'a' + 1);
    }
    Some(match key {
        k::space => 0x00,
        k::BackSpace => 0x08,
        k::Return | k::KP_Enter => 0x0d,
        k::Tab => 0x09,
        k::bracketleft => 0x1b,
        k::backslash => 0x1c,
        k::bracketright => 0x1d,
        _ => return None,
    })
}

fn key_to_bytes(key: gdk::keys::Key, state: gdk::ModifierType, app_cursor: bool) -> Option<Vec<u8>> {
    use gdk::keys::constants as k;
    let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
    let alt = state.contains(gdk::ModifierType::MOD1_MASK);
    if ctrl {
        if let Some(byte) = ctrl_byte(key) {
            return Some(vec![byte]);
        }
    }
    let modifier = 1
        + (shift as u8)
        + ((alt as u8) << 1)
        + ((ctrl as u8) << 2);
    let csi = |final_char: char, ss3: char| -> String {
        if modifier > 1 {
            format!("\x1b[1;{}{}", modifier, final_char)
        } else if app_cursor {
            format!("\x1bO{}", ss3)
        } else {
            format!("\x1b[{}", final_char)
        }
    };
    let tilde = |num: u8| -> String {
        if modifier > 1 {
            format!("\x1b[{};{}~", num, modifier)
        } else {
            format!("\x1b[{}~", num)
        }
    };
    let seq = match key {
        k::Return | k::KP_Enter => "\r".to_string(),
        k::BackSpace => "\x7f".to_string(),
        k::Tab if shift => "\x1b[Z".to_string(),
        k::Tab => "\t".to_string(),
        k::Escape => "\x1b".to_string(),
        k::Up => csi('A', 'A'),
        k::Down => csi('B', 'B'),
        k::Right => csi('C', 'C'),
        k::Left => csi('D', 'D'),
        k::Home => csi('H', 'H'),
        k::End => csi('F', 'F'),
        k::Page_Up => tilde(5),
        k::Page_Down => tilde(6),
        k::Insert => tilde(2),
        k::Delete => tilde(3),
        k::F1 => if modifier > 1 { format!("\x1b[1;{}P", modifier) } else { "\x1bOP".into() },
        k::F2 => if modifier > 1 { format!("\x1b[1;{}Q", modifier) } else { "\x1bOQ".into() },
        k::F3 => if modifier > 1 { format!("\x1b[1;{}R", modifier) } else { "\x1bOR".into() },
        k::F4 => if modifier > 1 { format!("\x1b[1;{}S", modifier) } else { "\x1bOS".into() },
        k::F5 => tilde(15),
        k::F6 => tilde(17),
        k::F7 => tilde(18),
        k::F8 => tilde(19),
        k::F9 => tilde(20),
        k::F10 => tilde(21),
        k::F11 => tilde(23),
        k::F12 => tilde(24),
        _ => {
            let c = key.to_unicode()?;
            let mut text = String::new();
            if alt {
                text.push('\x1b');
            }
            text.push(c);
            text
        }
    };
    Some(seq.into_bytes())
}

/// Browser-style tab strip: the notebook's own tabs are hidden and this row
/// shows one button per terminal, with the "+" button right after them.
#[derive(Clone)]
struct TabBar {
    strip: GtkBox,
    notebook: Notebook,
    panes: Rc<RefCell<Vec<Rc<RefCell<Pane>>>>>,
    titles: Rc<RefCell<Vec<String>>>,
}

fn refresh_tab_bar(bar: &TabBar) {
    for child in bar.strip.children() {
        bar.strip.remove(&child);
    }
    let current = bar.notebook.current_page().unwrap_or(0) as usize;
    let titles = bar.titles.borrow().clone();
    for (index, title) in titles.iter().enumerate() {
        let item = GtkBox::new(Orientation::Horizontal, 0);
        let select = gtk::ToggleButton::with_label(title);
        select.set_relief(gtk::ReliefStyle::None);
        select.set_active(index == current);
        {
            let bar = bar.clone();
            select.connect_clicked(move |_| {
                bar.notebook.set_current_page(Some(index as u32));
            });
        }
        item.pack_start(&select, true, true, 0);

        let close = Button::new();
        close.set_relief(gtk::ReliefStyle::None);
        close.set_image(Some(&gtk::Image::from_icon_name(
            Some("window-close-symbolic"),
            gtk::IconSize::Menu,
        )));
        {
            let bar = bar.clone();
            close.connect_clicked(move |_| {
                if bar.notebook.n_pages() > 1 {
                    bar.titles.borrow_mut().remove(index);
                    bar.panes.borrow_mut().remove(index);
                    bar.notebook.remove_page(Some(index as u32));
                    refresh_tab_bar(&bar);
                }
            });
        }
        item.pack_start(&close, false, false, 0);
        item.show_all();
        bar.strip.pack_start(&item, false, false, 0);
    }
}

fn main() {
    let app = Application::builder()
        .application_id("org.oulinux.TerminalGtk")
        .build();
    app.connect_activate(|app| {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("OU Terminal")
            .default_width(1000)
            .default_height(620)
            .build();
        let header = HeaderBar::new();
        header.set_title(Some("OU Terminal"));
        header.set_subtitle(Some("GTK3"));
        header.set_show_close_button(true);
        window.set_titlebar(Some(&header));

        let notebook = Notebook::new();
        // The tab bar is drawn by hand (see TabBar) so the "+" button can sit
        // right next to the terminal tabs.
        notebook.set_show_tabs(false);
        let root = GtkBox::new(Orientation::Vertical, 0);
        let tab_strip = GtkBox::new(Orientation::Horizontal, 0);
        let tabs_holder = GtkBox::new(Orientation::Horizontal, 0);
        tab_strip.pack_start(&tabs_holder, false, false, 0);
        root.pack_start(&tab_strip, false, false, 0);
        root.pack_start(&notebook, true, true, 0);
        window.add(&root);

        let panes: Rc<RefCell<Vec<Rc<RefCell<Pane>>>>> = Rc::new(RefCell::new(Vec::new()));
        let titles: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let tab_seq: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
        let bar = TabBar {
            strip: tabs_holder,
            notebook: notebook.clone(),
            panes: panes.clone(),
            titles: titles.clone(),
        };
        {
            let bar = bar.clone();
            notebook.connect_switch_page(move |nb, _, page| {
                if let Some(child) = nb.nth_page(Some(page)) {
                    child.grab_focus();
                }
                refresh_tab_bar(&bar);
            });
        }

        let add_tab: Rc<dyn Fn()> = {
            let notebook = notebook.clone();
            let panes = panes.clone();
            let titles = titles.clone();
            let tab_seq = tab_seq.clone();
            let bar = bar.clone();
            Rc::new(move || {
                let pane = Rc::new(RefCell::new(Pane::new(80, 24)));
                let area = DrawingArea::new();
                area.set_can_focus(true);
                area.add_events(
                    gdk::EventMask::BUTTON_PRESS_MASK
                        | gdk::EventMask::BUTTON_RELEASE_MASK
                        | gdk::EventMask::POINTER_MOTION_MASK
                        | gdk::EventMask::SCROLL_MASK,
                );

                {
                    let pane = pane.clone();
                    area.connect_draw(move |area, cr| {
                        let mut p = pane.borrow_mut();
                        draw(&mut p, area, cr);
                        // Stop here: the default handler would repaint the
                        // theme background over our black terminal.
                        glib::Propagation::Stop
                    });
                }
                {
                    let pane = pane.clone();
                    area.connect_scroll_event(move |area, event| {
                        let mut p = pane.borrow_mut();
                        let shift = event.state().contains(gdk::ModifierType::SHIFT_MASK);
                        let delta = event.scroll_deltas().map(|(_, y)| y).unwrap_or(0.0);
                        if p.term.grid.mouse_mode != 0 && !shift {
                            let (cw, ch) = cell_metrics(area);
                            let (col, row) =
                                cell_at(event.position().0, event.position().1, cw, ch, p.last_grid);
                            let b = if delta > 0.0 {
                                MouseButton::WheelUp
                            } else {
                                MouseButton::WheelDown
                            };
                            for _ in 0..(delta.abs().ceil() as i32).clamp(1, 5) {
                                if let Some(bytes) = p.term.grid.encode_mouse(
                                    MouseKind::Wheel, b, col, row, shift, false, false,
                                ) {
                                    if let Some(pty) = &mut p.pty {
                                        pty.write(&bytes);
                                    }
                                }
                            }
                            return glib::Propagation::Stop;
                        }
                        let max = p.term.grid.history.len();
                        if delta > 0.0 {
                            p.scroll = (p.scroll + 3).min(max);
                        } else {
                            p.scroll = p.scroll.saturating_sub(3);
                        }
                        glib::Propagation::Proceed
                    });
                }
                {
                    let pane = pane.clone();
                    area.connect_button_press_event(move |area, event| {
                        area.grab_focus();
                        let mut p = pane.borrow_mut();
                        let state = event.state();
                        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
                        let alt = state.contains(gdk::ModifierType::MOD1_MASK);
                        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
                        let (cw, ch) = cell_metrics(area);
                        let (col, row) =
                            cell_at(event.position().0, event.position().1, cw, ch, p.last_grid);
                        let button = match event.button() {
                            1 => MouseButton::Left,
                            2 => MouseButton::Middle,
                            3 => MouseButton::Right,
                            _ => return glib::Propagation::Proceed,
                        };
                        if p.term.grid.mouse_mode != 0 && !shift {
                            p.forward_mouse = true;
                            if let Some(bytes) = p.term.grid.encode_mouse(
                                MouseKind::Press, button, col, row, shift, alt, ctrl,
                            ) {
                                if let Some(pty) = &mut p.pty {
                                    pty.write(&bytes);
                                }
                            }
                            return glib::Propagation::Stop;
                        }
                        if event.button() != 1 {
                            return glib::Propagation::Proceed;
                        }
                        let at = p.abs_pos(col, row);
                        if event.event_type() == gdk::EventType::DoubleButtonPress {
                            p.selection = Some(p.word_at(at));
                            p.selecting = false;
                        } else {
                            p.selection = Some(Selection { start: at, end: at });
                            p.selecting = true;
                        }
                        glib::Propagation::Stop
                    });
                }
                {
                    let pane = pane.clone();
                    area.connect_motion_notify_event(move |area, event| {
                        let mut p = pane.borrow_mut();
                        let state = event.state();
                        if p.forward_mouse {
                            let mode = p.term.grid.mouse_mode;
                            let any_button = state.intersects(
                                gdk::ModifierType::BUTTON1_MASK
                                    | gdk::ModifierType::BUTTON2_MASK
                                    | gdk::ModifierType::BUTTON3_MASK,
                            );
                            if mode == 1003 || (mode == 1002 && any_button) {
                                let button = if state.contains(gdk::ModifierType::BUTTON1_MASK) {
                                    MouseButton::Left
                                } else if state.contains(gdk::ModifierType::BUTTON2_MASK) {
                                    MouseButton::Middle
                                } else if state.contains(gdk::ModifierType::BUTTON3_MASK) {
                                    MouseButton::Right
                                } else {
                                    MouseButton::None
                                };
                                let (cw, ch) = cell_metrics(area);
                                let (col, row) = cell_at(
                                    event.position().0, event.position().1, cw, ch, p.last_grid,
                                );
                                if let Some(bytes) = p.term.grid.encode_mouse(
                                    MouseKind::Motion,
                                    button,
                                    col,
                                    row,
                                    state.contains(gdk::ModifierType::SHIFT_MASK),
                                    state.contains(gdk::ModifierType::MOD1_MASK),
                                    state.contains(gdk::ModifierType::CONTROL_MASK),
                                ) {
                                    if let Some(pty) = &mut p.pty {
                                        pty.write(&bytes);
                                    }
                                }
                            }
                            return glib::Propagation::Stop;
                        }
                        if !p.selecting {
                            return glib::Propagation::Proceed;
                        }
                        let (cw, ch) = cell_metrics(area);
                        let (col, row) =
                            cell_at(event.position().0, event.position().1, cw, ch, p.last_grid);
                        let at = p.abs_pos(col, row);
                        if let Some(sel) = &mut p.selection {
                            sel.end = at;
                        }
                        area.queue_draw();
                        glib::Propagation::Stop
                    });
                }
                {
                    let pane = pane.clone();
                    area.connect_button_release_event(move |area, event| {
                        let mut p = pane.borrow_mut();
                        if p.forward_mouse {
                            p.forward_mouse = false;
                            let button = match event.button() {
                                1 => MouseButton::Left,
                                2 => MouseButton::Middle,
                                3 => MouseButton::Right,
                                _ => MouseButton::None,
                            };
                            let state = event.state();
                            let (cw, ch) = cell_metrics(area);
                            let (col, row) = cell_at(
                                event.position().0, event.position().1, cw, ch, p.last_grid,
                            );
                            if let Some(bytes) = p.term.grid.encode_mouse(
                                MouseKind::Release,
                                button,
                                col,
                                row,
                                state.contains(gdk::ModifierType::SHIFT_MASK),
                                state.contains(gdk::ModifierType::MOD1_MASK),
                                state.contains(gdk::ModifierType::CONTROL_MASK),
                            ) {
                                if let Some(pty) = &mut p.pty {
                                    pty.write(&bytes);
                                }
                            }
                            return glib::Propagation::Stop;
                        }
                        p.selecting = false;
                        glib::Propagation::Proceed
                    });
                }
                {
                    let pane = pane.clone();
                    area.connect_key_press_event(move |_, event| {
                        let mut p = pane.borrow_mut();
                        let state = event.state();
                        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
                        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
                        if ctrl && shift {
                            use gdk::keys::constants as k;
                            match event.keyval() {
                                k::C => {
                                    let text = p.selection_text();
                                    let copy = if text.is_empty() { p.term.text() } else { text };
                                    let clipboard =
                                        gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
                                    clipboard.set_text(&copy);
                                    return glib::Propagation::Stop;
                                }
                                k::V => {
                                    let clipboard =
                                        gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
                                    if let Some(text) = clipboard.wait_for_text() {
                                        let bracketed = p.term.grid.bracketed_paste;
                                        let mut data = Vec::new();
                                        if bracketed {
                                            data.extend_from_slice(b"\x1b[200~");
                                        }
                                        data.extend_from_slice(text.as_bytes());
                                        if bracketed {
                                            data.extend_from_slice(b"\x1b[201~");
                                        }
                                        if let Some(pty) = &mut p.pty {
                                            pty.write(&data);
                                        }
                                        p.selection = None;
                                    }
                                    return glib::Propagation::Stop;
                                }
                                _ => {}
                            }
                        }
                        if let Some(bytes) =
                            key_to_bytes(event.keyval(), state, p.term.grid.app_cursor)
                        {
                            if let Some(pty) = &mut p.pty {
                                pty.write(&bytes);
                            }
                            p.selection = None;
                            p.scroll = 0;
                        }
                        glib::Propagation::Stop
                    });
                }

                let index = notebook.append_page(&area, None::<&gtk::Label>);
                let number = {
                    let mut seq = tab_seq.borrow_mut();
                    *seq += 1;
                    *seq
                };
                titles.borrow_mut().push(format!("Terminal {number}"));
                panes.borrow_mut().push(pane);
                notebook.set_current_page(Some(index));
                refresh_tab_bar(&bar);
                area.grab_focus();
                // the notebook finishes its own focus handling after this
                // signal, so grab it again once the dust settles
                let area_idle = area.clone();
                glib::timeout_add_local(Duration::from_millis(150), move || {
                    area_idle.grab_focus();
                    glib::ControlFlow::Break
                });
            })
        };

        add_tab();

        // Tab shortcuts, matching the egui frontend: Ctrl+Shift+T opens a
        // tab, Ctrl+Shift+W closes the current one, Ctrl+Tab cycles.
        // Connected on the window so it runs before the terminal sees the key.
        {
            let notebook = notebook.clone();
            let panes = panes.clone();
            let titles = titles.clone();
            let bar = bar.clone();
            let add_tab = add_tab.clone();
            window.connect_key_press_event(move |_, event| {
                use gdk::keys::constants as k;
                let state = event.state();
                if !state.contains(gdk::ModifierType::CONTROL_MASK) {
                    return glib::Propagation::Proceed;
                }
                let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
                match event.keyval() {
                    k::T if shift => {
                        add_tab();
                        glib::Propagation::Stop
                    }
                    k::W if shift => {
                        if notebook.n_pages() > 1 {
                            if let Some(page) = notebook.current_page() {
                                titles.borrow_mut().remove(page as usize);
                                panes.borrow_mut().remove(page as usize);
                                notebook.remove_page(Some(page));
                                refresh_tab_bar(&bar);
                            }
                        }
                        glib::Propagation::Stop
                    }
                    k::Tab | k::ISO_Left_Tab => {
                        let pages = notebook.n_pages() as i32;
                        if pages > 1 {
                            let current = notebook.current_page().unwrap_or(0) as i32;
                            let delta = if shift { -1 } else { 1 };
                            let next = (current + delta).rem_euclid(pages);
                            notebook.set_current_page(Some(next as u32));
                        }
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
        }

        let new_tab = Button::with_label("+");
        new_tab.set_relief(gtk::ReliefStyle::None);
        new_tab.set_tooltip_text(Some("New tab (Ctrl+Shift+T)"));
        tab_strip.pack_start(&new_tab, false, false, 0);
        {
            let add_tab = add_tab.clone();
            new_tab.connect_clicked(move |_| add_tab());
        }

        // pump every PTY
        {
            let panes = panes.clone();
            let notebook = notebook.clone();
            glib::timeout_add_local(Duration::from_millis(16), move || {
                let mut got = false;
                for pane in panes.borrow().iter() {
                    got |= pane.borrow_mut().pump();
                }
                if got {
                    if let Some(page) = notebook.current_page() {
                        if let Some(child) = notebook.nth_page(Some(page)) {
                            child.queue_draw();
                        }
                    }
                }
                glib::ControlFlow::Continue
            });
        }

        window.show_all();
    });
    app.run();
}
