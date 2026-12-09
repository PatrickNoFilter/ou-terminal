//! Terminal grid and ANSI parser for OU Terminal.

use egui::Color32;
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermColor {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

impl TermColor {
    pub fn resolve(self, ansi: &[Color32; 16], default: Color32, bold: bool) -> Color32 {
        match self {
            TermColor::Default => default,
            TermColor::Indexed(i) => {
                if bold && i < 8 {
                    ansi[(i + 8) as usize]
                } else if (i as usize) < 16 {
                    ansi[i as usize]
                } else if i < 232 {
                    let n = i - 16;
                    let r = (n / 36) % 6;
                    let g = (n / 6) % 6;
                    let b = n % 6;
                    let level = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
                    Color32::from_rgb(level(r), level(g), level(b))
                } else {
                    let v = 8 + (i - 232) * 10;
                    Color32::from_rgb(v, v, v)
                }
            }
            TermColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub underline: bool,
    pub inverse: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: TermColor::Default,
            bg: TermColor::Default,
            bold: false,
            underline: false,
            inverse: false,
        }
    }
}

impl Cell {
    pub fn is_continuation(&self) -> bool {
        self.ch == '\0'
    }

    pub fn resolved(&self, ansi: &[Color32; 16], default_fg: Color32, default_bg: Color32) -> (Color32, Color32) {
        let mut fg = self.fg.resolve(ansi, default_fg, self.bold);
        let mut bg = self.bg.resolve(ansi, default_bg, false);
        if self.inverse {
            std::mem::swap(&mut fg, &mut bg);
        }
        (fg, bg)
    }
}

const HISTORY_LIMIT: usize = 5000;

pub struct Grid {
    pub cells: Vec<Vec<Cell>>,
    pub cols: usize,
    pub rows: usize,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub cursor_visible: bool,
    pub app_cursor: bool,
    pub bracketed_paste: bool,
    pub mouse_mode: u16,
    pub mouse_sgr: bool,
    pub history: Vec<Vec<Cell>>,
    pub title: String,
    pub alt_screen: bool,
    scroll_top: usize,
    scroll_bottom: usize,
    pending_wrap: bool,
    saved_cursor: (usize, usize),
    main_cells: Vec<Vec<Cell>>,
    main_cursor: (usize, usize),
    fg: TermColor,
    bg: TermColor,
    bold: bool,
    underline: bool,
    inverse: bool,
}

impl Grid {
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(2);
        Self {
            cells: vec![vec![Cell::default(); cols]; rows],
            cols,
            rows,
            cursor_row: 0,
            cursor_col: 0,
            cursor_visible: true,
            app_cursor: false,
            bracketed_paste: false,
            mouse_mode: 0,
            mouse_sgr: false,
            history: Vec::new(),
            title: "OU Terminal".to_string(),
            alt_screen: false,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            pending_wrap: false,
            saved_cursor: (0, 0),
            main_cells: Vec::new(),
            main_cursor: (0, 0),
            fg: TermColor::Default,
            bg: TermColor::Default,
            bold: false,
            underline: false,
            inverse: false,
        }
    }

    fn blank_line(&self) -> Vec<Cell> {
        vec![Cell::default(); self.cols]
    }

    fn reset_attrs(&mut self) {
        self.fg = TermColor::Default;
        self.bg = TermColor::Default;
        self.bold = false;
        self.underline = false;
        self.inverse = false;
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(2);
        let rows = rows.max(2);
        if cols == self.cols && rows == self.rows {
            return;
        }
        while self.cells.len() > rows {
            if self.cursor_row >= rows && !self.alt_screen {
                let line = self.cells.remove(0);
                self.history.push(line);
                if self.history.len() > HISTORY_LIMIT {
                    self.history.remove(0);
                }
                self.cursor_row -= 1;
            } else {
                self.cells.pop();
            }
        }
        while self.cells.len() < rows {
            self.cells.push(self.blank_line());
        }
        for line in &mut self.cells {
            line.resize(cols, Cell::default());
        }
        self.cols = cols;
        self.rows = rows;
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor_row = self.cursor_row.min(rows - 1);
        self.cursor_col = self.cursor_col.min(cols - 1);
        self.pending_wrap = false;
    }

    fn scroll_up_region(&mut self, top: usize, bottom: usize, count: usize) {
        for _ in 0..count {
            if top > bottom || bottom >= self.rows {
                return;
            }
            let line = self.cells[top].clone();
            if top == 0 && !self.alt_screen {
                self.history.push(line);
                if self.history.len() > HISTORY_LIMIT {
                    self.history.remove(0);
                }
            }
            for row in top..bottom {
                self.cells[row] = self.cells[row + 1].clone();
            }
            self.cells[bottom] = self.blank_line();
        }
    }

    fn scroll_down_region(&mut self, top: usize, bottom: usize, count: usize) {
        for _ in 0..count {
            if top > bottom || bottom >= self.rows {
                return;
            }
            for row in (top + 1..=bottom).rev() {
                self.cells[row] = self.cells[row - 1].clone();
            }
            self.cells[top] = self.blank_line();
        }
    }

    fn linefeed(&mut self) {
        self.pending_wrap = false;
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up_region(self.scroll_top, self.scroll_bottom, 1);
        } else if self.cursor_row + 1 < self.rows {
            self.cursor_row += 1;
        }
    }

    fn reverse_linefeed(&mut self) {
        self.pending_wrap = false;
        if self.cursor_row == self.scroll_top {
            self.scroll_down_region(self.scroll_top, self.scroll_bottom, 1);
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
        }
    }

    fn print(&mut self, c: char) {
        let width = UnicodeWidthChar::width(c).unwrap_or(1);
        if width == 0 {
            return;
        }
        if self.pending_wrap {
            self.cursor_col = 0;
            self.linefeed();
        }
        if self.cursor_row >= self.rows {
            return;
        }
        let row = self.cursor_row;
        let col = self.cursor_col;
        if col < self.cols {
            self.cells[row][col] = Cell {
                ch: c,
                fg: self.fg,
                bg: self.bg,
                bold: self.bold,
                underline: self.underline,
                inverse: self.inverse,
            };
            if width == 2 && col + 1 < self.cols {
                self.cells[row][col + 1] = Cell {
                    ch: '\0',
                    fg: self.fg,
                    bg: self.bg,
                    bold: self.bold,
                    underline: self.underline,
                    inverse: self.inverse,
                };
            }
        }
        let next = col + width;
        if next >= self.cols {
            self.cursor_col = self.cols - 1;
            self.pending_wrap = true;
        } else {
            self.cursor_col = next;
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x0a..=0x0c => self.linefeed(),
            0x0d => {
                self.cursor_col = 0;
                self.pending_wrap = false;
            }
            0x08 => {
                if self.cursor_col > 0 {
                    self.cursor_col -= 1;
                }
                self.pending_wrap = false;
            }
            0x09 => {
                let next = ((self.cursor_col / 8) + 1) * 8;
                self.cursor_col = next.min(self.cols - 1);
                self.pending_wrap = false;
            }
            _ => {}
        }
    }

    fn erase_in_line(&mut self, mode: u16) {
        let row = self.cursor_row;
        let col = self.cursor_col;
        match mode {
            0 => {
                for c in col..self.cols {
                    self.cells[row][c] = Cell::default();
                }
            }
            1 => {
                for c in 0..=col.min(self.cols - 1) {
                    self.cells[row][c] = Cell::default();
                }
            }
            _ => {
                for c in 0..self.cols {
                    self.cells[row][c] = Cell::default();
                }
            }
        }
    }

    fn erase_in_display(&mut self, mode: u16) {
        match mode {
            0 => {
                self.erase_in_line(0);
                for r in self.cursor_row + 1..self.rows {
                    self.cells[r] = self.blank_line();
                }
            }
            1 => {
                self.erase_in_line(1);
                for r in 0..self.cursor_row {
                    self.cells[r] = self.blank_line();
                }
            }
            2 => {
                for r in 0..self.rows {
                    self.cells[r] = self.blank_line();
                }
            }
            3 => {
                self.history.clear();
                for r in 0..self.rows {
                    self.cells[r] = self.blank_line();
                }
            }
            _ => {}
        }
    }

    fn set_cursor(&mut self, row: u16, col: u16) {
        self.cursor_row = (row.saturating_sub(1) as usize).min(self.rows - 1);
        self.cursor_col = (col.saturating_sub(1) as usize).min(self.cols - 1);
        self.pending_wrap = false;
    }

    fn sgr(&mut self, ps: &[u16]) {
        let mut i = 0;
        if ps.is_empty() {
            self.reset_attrs();
            return;
        }
        while i < ps.len() {
            match ps[i] {
                0 => self.reset_attrs(),
                1 => self.bold = true,
                4 => self.underline = true,
                7 => self.inverse = true,
                22 => self.bold = false,
                24 => self.underline = false,
                27 => self.inverse = false,
                30..=37 => self.fg = TermColor::Indexed((ps[i] - 30) as u8),
                38 => {
                    if let Some((color, used)) = extended_color(&ps[i..]) {
                        self.fg = color;
                        i += used;
                    }
                }
                39 => self.fg = TermColor::Default,
                40..=47 => self.bg = TermColor::Indexed((ps[i] - 40) as u8),
                48 => {
                    if let Some((color, used)) = extended_color(&ps[i..]) {
                        self.bg = color;
                        i += used;
                    }
                }
                49 => self.bg = TermColor::Default,
                90..=97 => self.fg = TermColor::Indexed((ps[i] - 90 + 8) as u8),
                100..=107 => self.bg = TermColor::Indexed((ps[i] - 100 + 8) as u8),
                _ => {}
            }
            i += 1;
        }
    }

    fn enter_alt_screen(&mut self) {
        if self.alt_screen {
            return;
        }
        self.main_cells = self.cells.clone();
        self.main_cursor = (self.cursor_row, self.cursor_col);
        self.cells = vec![self.blank_line(); self.rows];
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.alt_screen = true;
        self.pending_wrap = false;
    }

    fn leave_alt_screen(&mut self) {
        if !self.alt_screen {
            return;
        }
        self.cells = std::mem::take(&mut self.main_cells);
        self.cursor_row = self.main_cursor.0.min(self.rows - 1);
        self.cursor_col = self.main_cursor.1.min(self.cols - 1);
        self.alt_screen = false;
        self.pending_wrap = false;
    }

    fn set_mode(&mut self, private: bool, mode: u16, on: bool) {
        if private {
            match mode {
                1 => self.app_cursor = on,
                25 => self.cursor_visible = on,
                47 | 1047 | 1049 => {
                    if on {
                        self.enter_alt_screen();
                    } else {
                        self.leave_alt_screen();
                    }
                }
                2004 => self.bracketed_paste = on,
                9 => self.mouse_mode = if on { 9 } else { 0 },
                1000 | 1002 | 1003 => {
                    if on {
                        self.mouse_mode = mode;
                    } else if self.mouse_mode == mode {
                        self.mouse_mode = 0;
                    }
                }
                1006 => self.mouse_sgr = on,
                _ => {}
            }
        }
    }

    fn csi(&mut self, ps: &[u16], private: bool, action: char) {
        let p = |idx: usize, default: u16| -> u16 {
            ps.get(idx).copied().filter(|v| *v != 0).unwrap_or(default)
        };
        if !matches!(action, 'm') {
            self.pending_wrap = false;
        }
        match action {
            'A' => self.cursor_row = self.cursor_row.saturating_sub(p(0, 1) as usize),
            'B' | 'e' => self.cursor_row = (self.cursor_row + p(0, 1) as usize).min(self.rows - 1),
            'C' | 'a' => self.cursor_col = (self.cursor_col + p(0, 1) as usize).min(self.cols - 1),
            'D' => self.cursor_col = self.cursor_col.saturating_sub(p(0, 1) as usize),
            'E' => {
                self.cursor_row = (self.cursor_row + p(0, 1) as usize).min(self.rows - 1);
                self.cursor_col = 0;
            }
            'F' => {
                self.cursor_row = self.cursor_row.saturating_sub(p(0, 1) as usize);
                self.cursor_col = 0;
            }
            'G' | '`' => self.cursor_col = (p(0, 1) as usize - 1).min(self.cols - 1),
            'H' | 'f' => self.set_cursor(p(0, 1), p(1, 1)),
            'd' => self.cursor_row = (p(0, 1) as usize - 1).min(self.rows - 1),
            'J' => self.erase_in_display(ps.first().copied().unwrap_or(0)),
            'K' => self.erase_in_line(ps.first().copied().unwrap_or(0)),
            'L' => {
                let n = p(0, 1) as usize;
                if self.cursor_row >= self.scroll_top && self.cursor_row <= self.scroll_bottom {
                    self.scroll_down_region(self.cursor_row, self.scroll_bottom, n);
                }
            }
            'M' => {
                let n = p(0, 1) as usize;
                if self.cursor_row >= self.scroll_top && self.cursor_row <= self.scroll_bottom {
                    self.scroll_up_region(self.cursor_row, self.scroll_bottom, n);
                }
            }
            'P' => {
                let n = (p(0, 1) as usize).min(self.cols - self.cursor_col);
                let row = self.cursor_row;
                let col = self.cursor_col;
                for c in col..self.cols {
                    self.cells[row][c] = if c + n < self.cols {
                        self.cells[row][c + n]
                    } else {
                        Cell::default()
                    };
                }
            }
            '@' => {
                let n = (p(0, 1) as usize).min(self.cols - self.cursor_col);
                let row = self.cursor_row;
                let col = self.cursor_col;
                for c in (col..self.cols).rev() {
                    self.cells[row][c] = if c >= col + n {
                        self.cells[row][c - n]
                    } else {
                        Cell::default()
                    };
                }
            }
            'X' => {
                let n = (p(0, 1) as usize).min(self.cols - self.cursor_col);
                for c in self.cursor_col..self.cursor_col + n {
                    self.cells[self.cursor_row][c] = Cell::default();
                }
            }
            'S' => self.scroll_up_region(self.scroll_top, self.scroll_bottom, p(0, 1) as usize),
            'T' => self.scroll_down_region(self.scroll_top, self.scroll_bottom, p(0, 1) as usize),
            'r' => {
                let top = p(0, 1) as usize - 1;
                let bottom = (p(1, self.rows as u16) as usize - 1).min(self.rows - 1);
                if top < bottom {
                    self.scroll_top = top;
                    self.scroll_bottom = bottom;
                    self.cursor_row = 0;
                    self.cursor_col = 0;
                }
            }
            's' => self.saved_cursor = (self.cursor_row, self.cursor_col),
            'u' => {
                self.cursor_row = self.saved_cursor.0.min(self.rows - 1);
                self.cursor_col = self.saved_cursor.1.min(self.cols - 1);
            }
            'm' => self.sgr(ps),
            'h' => self.set_mode(private, ps.first().copied().unwrap_or(0), true),
            'l' => self.set_mode(private, ps.first().copied().unwrap_or(0), false),
            _ => {}
        }
    }

    /// Encode a mouse event for the terminal application, if it asked for
    /// mouse reporting (DEC modes 9/1000/1002/1003, SGR 1006 or X10).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_mouse(
        &self,
        kind: MouseKind,
        button: MouseButton,
        col: usize,
        row: usize,
        shift: bool,
        alt: bool,
        ctrl: bool,
    ) -> Option<Vec<u8>> {
        if self.mouse_mode == 0 {
            return None;
        }
        if kind == MouseKind::Motion && self.mouse_mode == 1000 {
            return None;
        }
        let mut cb: u8 = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            MouseButton::WheelUp => 64,
            MouseButton::WheelDown => 65,
            MouseButton::None => 3,
        };
        match kind {
            MouseKind::Press | MouseKind::Wheel => {}
            MouseKind::Release => {
                if !self.mouse_sgr {
                    cb = 3;
                }
            }
            MouseKind::Motion => cb += 32,
        }
        if shift {
            cb += 4;
        }
        if alt {
            cb += 8;
        }
        if ctrl {
            cb += 16;
        }
        let x = col + 1;
        let y = row + 1;
        if self.mouse_sgr {
            let final_char = if kind == MouseKind::Release { 'm' } else { 'M' };
            Some(format!("\x1b[<{};{};{}{}", cb, x, y, final_char).into_bytes())
        } else {
            if x > 223 || y > 223 {
                return None;
            }
            Some(vec![0x1b, b'[', b'M', 32 + cb, 32 + x as u8, 32 + y as u8])
        }
    }

    fn esc(&mut self, byte: u8) {
        self.pending_wrap = false;
        match byte {
            b'7' => self.saved_cursor = (self.cursor_row, self.cursor_col),
            b'8' => {
                self.cursor_row = self.saved_cursor.0.min(self.rows - 1);
                self.cursor_col = self.saved_cursor.1.min(self.cols - 1);
            }
            b'D' => self.linefeed(),
            b'M' => self.reverse_linefeed(),
            b'E' => {
                self.linefeed();
                self.cursor_col = 0;
            }
            b'c' => {
                self.cells = vec![self.blank_line(); self.rows];
                self.cursor_row = 0;
                self.cursor_col = 0;
                self.scroll_top = 0;
                self.scroll_bottom = self.rows - 1;
                self.reset_attrs();
            }
            _ => {}
        }
    }
}

fn extended_color(ps: &[u16]) -> Option<(TermColor, usize)> {
    match ps.get(1).copied()? {
        5 => {
            let idx = ps.get(2).copied()? as u8;
            Some((TermColor::Indexed(idx), 2))
        }
        2 => {
            let r = ps.get(2).copied()? as u8;
            let g = ps.get(3).copied()? as u8;
            let b = ps.get(4).copied()? as u8;
            Some((TermColor::Rgb(r, g, b), 4))
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Press,
    Release,
    Motion,
    Wheel,
}

struct Performer<'a> {
    grid: &'a mut Grid,
}

impl vte::Perform for Performer<'_> {
    fn print(&mut self, c: char) {
        self.grid.print(c);
    }

    fn execute(&mut self, byte: u8) {
        self.grid.execute(byte);
    }

    fn hook(&mut self, _params: &vte::Params, _intermediates: &[u8], _ignore: bool, _action: char) {}

    fn put(&mut self, _byte: u8) {}

    fn unhook(&mut self) {}

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        if let Some(first) = params.first() {
            let code = String::from_utf8_lossy(first);
            if (code == "0" || code == "2") && params.len() > 1 {
                let title: Vec<u8> = params[1..].iter().flat_map(|s| s.iter().copied()).collect();
                let title = String::from_utf8_lossy(&title).trim().to_string();
                if !title.is_empty() {
                    self.grid.title = title;
                }
            }
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, intermediates: &[u8], _ignore: bool, action: char) {
        let ps: Vec<u16> = params.iter().flatten().copied().collect();
        let private = intermediates.contains(&b'?');
        self.grid.csi(&ps, private, action);
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        self.grid.esc(byte);
    }
}

pub struct Terminal {
    pub grid: Grid,
    parser: vte::Parser,
}

impl Terminal {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            grid: Grid::new(cols, rows),
            parser: vte::Parser::new(),
        }
    }

    pub fn process(&mut self, bytes: &[u8]) {
        let Self { parser, grid } = self;
        let mut performer = Performer { grid };
        for &byte in bytes {
            parser.advance(&mut performer, byte);
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.grid.resize(cols, rows);
    }

    /// Plain text of the visible grid (used by tests and copy-all).
    pub fn text(&self) -> String {
        self.grid
            .cells
            .iter()
            .map(|line| {
                line.iter()
                    .filter(|c| !c.is_continuation())
                    .map(|c| c.ch)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(term: &mut Terminal, s: &str) {
        term.process(s.as_bytes());
    }

    #[test]
    fn prints_and_wraps() {
        let mut t = Terminal::new(10, 3);
        feed(&mut t, "hello");
        assert_eq!(t.grid.cells[0][0].ch, 'h');
        assert_eq!(t.grid.cells[0][4].ch, 'o');
        assert_eq!(t.grid.cursor_col, 5);
        feed(&mut t, "world!!");
        // 5 + 7 chars in a 10-col grid: wraps after col 9
        assert_eq!(t.grid.cells[0][9].ch, 'd');
        assert_eq!(t.grid.cells[1][0].ch, '!');
    }

    #[test]
    fn newline_and_carriage_return() {
        let mut t = Terminal::new(20, 3);
        feed(&mut t, "abc\r\ndef");
        assert_eq!(t.grid.cells[0][0].ch, 'a');
        assert_eq!(t.grid.cells[1][0].ch, 'd');
        assert_eq!(t.grid.cursor_row, 1);
        assert_eq!(t.grid.cursor_col, 3);
    }

    #[test]
    fn sgr_colors() {
        let mut t = Terminal::new(20, 3);
        feed(&mut t, "\x1b[31mR\x1b[42mG\x1b[0mN");
        assert_eq!(t.grid.cells[0][0].fg, TermColor::Indexed(1));
        assert_eq!(t.grid.cells[0][1].bg, TermColor::Indexed(2));
        assert_eq!(t.grid.cells[0][2].fg, TermColor::Default);
    }

    #[test]
    fn truecolor() {
        let mut t = Terminal::new(20, 3);
        feed(&mut t, "\x1b[38;2;10;20;30mX");
        assert_eq!(t.grid.cells[0][0].fg, TermColor::Rgb(10, 20, 30));
    }

    #[test]
    fn erase_line() {
        let mut t = Terminal::new(10, 3);
        feed(&mut t, "abcdef\x1b[3D\x1b[K");
        assert_eq!(t.grid.cells[0][0].ch, 'a');
        assert_eq!(t.grid.cells[0][2].ch, 'c');
        assert_eq!(t.grid.cells[0][3].ch, ' ');
    }

    #[test]
    fn cursor_position() {
        let mut t = Terminal::new(10, 5);
        feed(&mut t, "\x1b[3;4HX");
        assert_eq!(t.grid.cells[2][3].ch, 'X');
    }

    #[test]
    fn scrolling_keeps_history() {
        let mut t = Terminal::new(5, 2);
        feed(&mut t, "1\r\n2\r\n3");
        assert!(!t.grid.history.is_empty());
        assert_eq!(t.grid.history[0][0].ch, '1');
    }

    #[test]
    fn alt_screen_restores() {
        let mut t = Terminal::new(10, 3);
        feed(&mut t, "main");
        feed(&mut t, "\x1b[?1049h");
        feed(&mut t, "alt");
        assert_eq!(t.grid.cells[0][0].ch, 'a');
        feed(&mut t, "\x1b[?1049l");
        assert_eq!(t.grid.cells[0][0].ch, 'm');
    }

    #[test]
    fn sgr_mouse_reporting() {
        let mut t = Terminal::new(10, 5);
        feed(&mut t, "\x1b[?1002h\x1b[?1006h");
        let press = t
            .grid
            .encode_mouse(MouseKind::Press, MouseButton::Left, 2, 1, false, false, false)
            .unwrap();
        assert_eq!(press, b"\x1b[<0;3;2M");
        let release = t
            .grid
            .encode_mouse(MouseKind::Release, MouseButton::Left, 2, 1, false, false, false)
            .unwrap();
        assert_eq!(release, b"\x1b[<0;3;2m");
        let wheel = t
            .grid
            .encode_mouse(MouseKind::Wheel, MouseButton::WheelUp, 0, 0, false, false, false)
            .unwrap();
        assert_eq!(wheel, b"\x1b[<64;1;1M");
    }

    #[test]
    fn legacy_mouse_reporting() {
        let mut t = Terminal::new(10, 5);
        feed(&mut t, "\x1b[?1000h");
        let press = t
            .grid
            .encode_mouse(MouseKind::Press, MouseButton::Left, 0, 0, false, false, false)
            .unwrap();
        assert_eq!(press, vec![0x1b, b'[', b'M', 32, 33, 33]);
        let release = t
            .grid
            .encode_mouse(MouseKind::Release, MouseButton::Left, 0, 0, false, false, false)
            .unwrap();
        assert_eq!(release[3], 32 + 3);
    }

    #[test]
    fn mouse_disabled_by_default() {
        let t = Terminal::new(10, 5);
        assert!(t
            .grid
            .encode_mouse(MouseKind::Press, MouseButton::Left, 0, 0, false, false, false)
            .is_none());
    }

    #[test]
    fn resize_keeps_cursor_in_range() {
        let mut t = Terminal::new(20, 5);
        feed(&mut t, "\x1b[5;20H");
        t.resize(10, 3);
        assert!(t.grid.cursor_row < 3);
        assert!(t.grid.cursor_col < 10);
        assert_eq!(t.grid.cells.len(), 3);
        assert_eq!(t.grid.cells[0].len(), 10);
    }
}
