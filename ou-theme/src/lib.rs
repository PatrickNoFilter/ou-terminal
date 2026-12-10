//! OU Linux theme palettes, shared by OU Terminal and OU File Manager.
//!
//! The colours are the ones used by the GTK themes `OU-Utopia`,
//! `Canopy-City` and `Canopy-City-Blue` (see their `gtk.css`
//! `@define-color` lines), so the Rust apps match the OU Desktop.

use egui::{Color32, Stroke, Visuals};

/// Which OU theme is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Utopia,
    CanopyCity,
    CanopyCityBlue,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 3] = [
        ThemeKind::Utopia,
        ThemeKind::CanopyCity,
        ThemeKind::CanopyCityBlue,
    ];

    pub fn palette(self) -> Palette {
        match self {
            ThemeKind::Utopia => Palette::utopia(),
            ThemeKind::CanopyCity => Palette::canopy_city(),
            ThemeKind::CanopyCityBlue => Palette::canopy_city_blue(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::Utopia => "OU Utopia",
            ThemeKind::CanopyCity => "Canopy City",
            ThemeKind::CanopyCityBlue => "Canopy City Blue",
        }
    }

    /// Guess the theme from a GTK theme name (as stored by the desktop).
    pub fn from_gtk_name(name: &str) -> ThemeKind {
        let n = name.to_ascii_lowercase();
        if n.contains("blue") {
            ThemeKind::CanopyCityBlue
        } else if n.contains("canopy") {
            ThemeKind::CanopyCity
        } else {
            ThemeKind::Utopia
        }
    }
}

/// A single OU palette.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub name: &'static str,
    pub bg: Color32,
    pub base: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub fg: Color32,
    pub dim: Color32,
    pub leaf: Color32,
    pub moss: Color32,
    pub amber: Color32,
    /// Widget corner radius, adapted from the GTK theme's `border-radius`.
    pub radius: u8,
}

impl Palette {
    pub fn utopia() -> Self {
        Self {
            name: "OU Utopia",
            bg: Color32::from_rgb(0xee, 0xf6, 0xfc),
            base: Color32::from_rgb(0xff, 0xff, 0xff),
            raised: Color32::from_rgb(0xff, 0xff, 0xff),
            line: Color32::from_rgb(0xbc, 0xd5, 0xe8),
            fg: Color32::from_rgb(0x12, 0x30, 0x4d),
            dim: Color32::from_rgb(0x56, 0x72, 0x8c),
            leaf: Color32::from_rgb(0x1e, 0x9b, 0xe9),
            moss: Color32::from_rgb(0x12, 0x66, 0xb8),
            amber: Color32::from_rgb(0xff, 0x8a, 0x1f),
            radius: 6,
        }
    }

    pub fn canopy_city() -> Self {
        Self {
            name: "Canopy City",
            bg: Color32::from_rgb(0x17, 0x22, 0x1f),
            base: Color32::from_rgb(0x10, 0x1a, 0x18),
            raised: Color32::from_rgb(0x21, 0x32, 0x2d),
            line: Color32::from_rgb(0x2f, 0x47, 0x3f),
            fg: Color32::from_rgb(0xe4, 0xef, 0xe8),
            dim: Color32::from_rgb(0x8e, 0xa7, 0x9d),
            leaf: Color32::from_rgb(0x5f, 0xd0, 0x8a),
            moss: Color32::from_rgb(0x2e, 0x7d, 0x5b),
            amber: Color32::from_rgb(0xff, 0xc8, 0x57),
            radius: 6,
        }
    }

    pub fn canopy_city_blue() -> Self {
        Self {
            name: "Canopy City Blue",
            bg: Color32::from_rgb(0x17, 0x1b, 0x22),
            base: Color32::from_rgb(0x10, 0x13, 0x1a),
            raised: Color32::from_rgb(0x20, 0x27, 0x33),
            line: Color32::from_rgb(0x2e, 0x38, 0x48),
            fg: Color32::from_rgb(0xe4, 0xe9, 0xef),
            dim: Color32::from_rgb(0x8d, 0x97, 0xa8),
            leaf: Color32::from_rgb(0x5a, 0x8e, 0xd5),
            moss: Color32::from_rgb(0x2b, 0x4c, 0x80),
            amber: Color32::from_rgb(0xff, 0xc8, 0x57),
            radius: 6,
        }
    }

    pub fn is_dark(&self) -> bool {
        let [r, g, b, _] = self.bg.to_array();
        (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000 < 128
    }

    pub fn error(&self) -> Color32 {
        if self.is_dark() {
            Color32::from_rgb(0xe0, 0x6c, 0x75)
        } else {
            Color32::from_rgb(0xc0, 0x39, 0x2b)
        }
    }

    /// 16 ANSI colours for the terminal, tuned to the OU palette.
    pub fn ansi(&self) -> [Color32; 16] {
        [
            Color32::from_rgb(0x2a, 0x2f, 0x3a),
            Color32::from_rgb(0xe0, 0x6c, 0x75),
            Color32::from_rgb(0x5f, 0xd0, 0x8a),
            Color32::from_rgb(0xff, 0xc8, 0x57),
            Color32::from_rgb(0x5a, 0x8e, 0xd5),
            Color32::from_rgb(0xc6, 0x78, 0xdd),
            Color32::from_rgb(0x56, 0xb6, 0xc2),
            Color32::from_rgb(0xc8, 0xcd, 0xd6),
            Color32::from_rgb(0x5a, 0x62, 0x6f),
            Color32::from_rgb(0xff, 0x7b, 0x86),
            Color32::from_rgb(0x79, 0xe8, 0xa4),
            Color32::from_rgb(0xff, 0xd6, 0x82),
            Color32::from_rgb(0x7a, 0xab, 0xeb),
            Color32::from_rgb(0xe0, 0x99, 0xf6),
            Color32::from_rgb(0x71, 0xd1, 0xdd),
            Color32::from_rgb(0xff, 0xff, 0xff),
        ]
    }

    /// Build egui visuals from the palette.
    pub fn visuals(&self) -> Visuals {
        let mut v = if self.is_dark() {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let line = Stroke::new(1.0_f32, self.line);
        let fg = Stroke::new(1.0_f32, self.fg);

        v.override_text_color = Some(self.fg);
        v.window_fill = self.bg;
        v.panel_fill = self.bg;
        v.extreme_bg_color = self.base;
        v.faint_bg_color = self.raised;
        v.code_bg_color = self.base;
        v.hyperlink_color = self.leaf;
        v.warn_fg_color = self.amber;
        v.error_fg_color = self.error();
        v.window_stroke = line;
        v.selection.bg_fill = self.moss;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

        let radius = egui::CornerRadius::same(self.radius);
        v.window_corner_radius = radius;
        v.menu_corner_radius = radius;

        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.bg_stroke = line;
            w.fg_stroke = fg;
            w.corner_radius = radius;
        }
        v.widgets.noninteractive.bg_fill = self.bg;
        v.widgets.noninteractive.weak_bg_fill = self.bg;
        v.widgets.inactive.bg_fill = self.raised;
        v.widgets.inactive.weak_bg_fill = self.raised;
        v.widgets.hovered.bg_fill = mix(self.raised, self.leaf, 0.28);
        v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.leaf);
        v.widgets.active.bg_fill = mix(self.moss, self.leaf, 0.25);
        v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.leaf);
        v.widgets.open.bg_fill = mix(self.moss, self.leaf, 0.15);
        v.widgets.open.weak_bg_fill = v.widgets.open.bg_fill;
        v
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        style.visuals = self.visuals();
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.interact_size.y = 22.0;
        ctx.set_style(style);
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::canopy_city_blue()
    }
}

// ---------------------------------------------------------------------------
// Deployed-theme detection
//
// The apps do not carry a theme picker: they read the GTK theme that the
// desktop is actually using and derive the palette from its gtk.css
// `@define-color` lines.  Unknown themes fall back to the OU palette that
// matches the theme name.
// ---------------------------------------------------------------------------

use std::collections::HashMap;
use std::path::PathBuf;

fn command_output(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The GTK theme name currently deployed in the session.
pub fn system_theme_name() -> String {
    if let Ok(v) = std::env::var("OU_THEME") {
        if !v.trim().is_empty() {
            return v.trim().to_string();
        }
    }
    if let Ok(v) = std::env::var("GTK_THEME") {
        let v = v.split(':').next().unwrap_or("").trim();
        if !v.is_empty() {
            return v.to_string();
        }
    }
    if let Some(s) = command_output(
        "xfconf-query",
        &["-c", "xsettings", "-p", "/Net/ThemeName"],
    ) {
        return s;
    }
    if let Some(s) = command_output(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "gtk-theme"],
    ) {
        return s.trim_matches('\'').to_string();
    }
    if let Some(s) = ou_desktop_theme() {
        return s;
    }
    // last resort: the per-user GTK settings file
    if let Some(home) = std::env::var_os("HOME") {
        let path = PathBuf::from(home).join(".config/gtk-3.0/settings.ini");
        if let Ok(text) = std::fs::read_to_string(path) {
            for line in text.lines() {
                if let Some(value) = line.trim().strip_prefix("gtk-theme-name=") {
                    return value.trim().to_string();
                }
            }
        }
    }
    String::new()
}

fn json_string(text: &str, key: &str) -> Option<String> {
    let pos = text.find(&format!("\"{key}\""))?;
    let rest = &text[pos + key.len() + 2..];
    let rest = &rest[rest.find(':')? + 1..];
    let rest = &rest[rest.find('"')? + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn in_window(now: u32, start: u32, end: u32) -> bool {
    if start <= end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

fn parse_hhmm(value: &str) -> Option<u32> {
    let (h, m) = value.trim().split_once(':')?;
    Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
}

fn local_minutes() -> Option<u32> {
    let out = std::process::Command::new("date").arg("+%H:%M").output().ok()?;
    parse_hhmm(&String::from_utf8_lossy(&out.stdout))
}

/// The theme OU Desktop itself is using, from its config (works without
/// xfconf/gsettings, e.g. on the live ISO).
pub fn ou_desktop_theme() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    ou_desktop_theme_from(std::path::Path::new(&home))
}

fn ou_desktop_theme_from(home: &std::path::Path) -> Option<String> {
    let path = home.join(".config/ou-desktop/config.json");
    let text = std::fs::read_to_string(path).ok()?;
    let day = json_string(&text, "theme_day").unwrap_or_else(|| "OU-Utopia".to_string());
    let night =
        json_string(&text, "theme_night").unwrap_or_else(|| "Canopy-City-Blue".to_string());
    match json_string(&text, "mode").unwrap_or_else(|| "day".to_string()).as_str() {
        "night" => Some(night),
        "schedule" => {
            let start = json_string(&text, "night_start").unwrap_or_else(|| "19:00".to_string());
            let end = json_string(&text, "night_end").unwrap_or_else(|| "06:00".to_string());
            let now = local_minutes()?;
            let (a, b) = (parse_hhmm(&start)?, parse_hhmm(&end)?);
            Some(if in_window(now, a, b) { night } else { day })
        }
        _ => Some(day),
    }
}

/// Detect the palette of the deployed desktop theme.
pub fn detect() -> Palette {
    from_gtk_theme(&system_theme_name())
}

/// Load a theme by name: parse its gtk.css when available, otherwise fall
/// back to the matching built-in OU palette.
pub fn from_gtk_theme(name: &str) -> Palette {
    if !name.trim().is_empty() {
        let mut candidates = Vec::new();
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(
                PathBuf::from(home)
                    .join(".themes")
                    .join(name)
                    .join("gtk-3.0/gtk.css"),
            );
        }
        candidates.push(
            PathBuf::from("/usr/share/themes")
                .join(name)
                .join("gtk-3.0/gtk.css"),
        );
        for css in candidates {
            if let Ok(text) = std::fs::read_to_string(css) {
                if let Some(p) = Palette::from_css(&text) {
                    return p;
                }
            }
        }
    }
    ThemeKind::from_gtk_name(name).palette()
}

/// Polls the deployed GTK theme in the background so running apps follow
/// day/night switches without a restart.
pub struct ThemeWatcher {
    tx: std::sync::mpsc::Sender<Palette>,
    rx: std::sync::mpsc::Receiver<Palette>,
    busy: bool,
    last: std::time::Instant,
}

impl ThemeWatcher {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            tx,
            rx,
            busy: false,
            last: std::time::Instant::now(),
        }
    }

    /// Returns a new palette when the deployed theme changed.
    pub fn poll(&mut self) -> Option<Palette> {
        let mut latest = None;
        loop {
            match self.rx.try_recv() {
                Ok(palette) => {
                    self.busy = false;
                    latest = Some(palette);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.busy = false;
                    break;
                }
            }
        }
        if !self.busy && self.last.elapsed().as_secs() >= 8 {
            self.busy = true;
            self.last = std::time::Instant::now();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(detect());
            });
        }
        latest
    }
}

impl Default for ThemeWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Palette {
    /// Read the deployed desktop theme (GTK theme name -> gtk.css palette).
    pub fn detect() -> Palette {
        crate::detect()
    }

    /// Build a palette from a GTK stylesheet's `@define-color` declarations.
    pub fn from_css(css: &str) -> Option<Palette> {
        let mut defs: HashMap<String, String> = HashMap::new();
        for line in css.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("@define-color") else {
                continue;
            };
            let rest = rest.trim().trim_end_matches(';');
            let mut parts = rest.splitn(2, char::is_whitespace);
            if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
                defs.insert(name.trim().to_string(), value.trim().to_string());
            }
        }
        if defs.is_empty() {
            return None;
        }
        let resolve = |value: &str| resolve_value(value, &defs, 0);
        let get = |keys: &[&str]| -> Option<Color32> {
            keys.iter()
                .find_map(|k| defs.get(*k))
                .and_then(|v| resolve(v))
        };
        let fallback = ThemeKind::CanopyCityBlue.palette();
        let bg = get(&["theme_bg_color", "bg"]).unwrap_or(fallback.bg);
        let base = get(&["theme_base_color", "base"]).unwrap_or(fallback.base);
        let fg = get(&["theme_fg_color", "fg"]).unwrap_or(fallback.fg);
        let raised = get(&["raised"]).unwrap_or(base);
        let line = get(&["borders", "line"]).unwrap_or(fallback.line);
        let dim = get(&["dim"]).unwrap_or_else(|| mix(fg, bg, 0.55));
        let selection = get(&["theme_selected_bg_color", "moss"]).unwrap_or(fallback.moss);
        let leaf = get(&["leaf"]).unwrap_or(selection);
        let amber = get(&["amber"]).unwrap_or(fallback.amber);
        Some(Palette {
            name: "System",
            bg,
            base,
            raised,
            line,
            fg,
            dim,
            leaf,
            moss: selection,
            amber,
            radius: parse_radius(css).unwrap_or(6),
        })
    }
}

/// Most common non-zero `border-radius` in the stylesheet (clamped to 0..=16).
fn parse_radius(css: &str) -> Option<u8> {
    let mut counts: HashMap<u8, usize> = HashMap::new();
    for line in css.lines() {
        let Some(pos) = line.find("border-radius") else {
            continue;
        };
        let rest = line[pos + "border-radius".len()..].trim_start_matches([':', ' ']);
        if let Some(token) = rest
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .find(|t| !t.is_empty())
        {
            if let Ok(v) = token.parse::<f32>() {
                if v > 0.0 && v <= 16.0 {
                    *counts.entry(v.round() as u8).or_insert(0) += 1;
                }
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|(r, n)| (*n, std::cmp::Reverse(*r)))
        .map(|(r, _)| r)
}

fn resolve_value(value: &str, defs: &HashMap<String, String>, depth: usize) -> Option<Color32> {
    if depth > 8 {
        return None;
    }
    let v = value.trim().trim_end_matches(';').trim();
    if let Some(alias) = v.strip_prefix('@') {
        let target = defs.get(alias.trim())?;
        return resolve_value(target, defs, depth + 1);
    }
    parse_color(v)
}

fn parse_color(value: &str) -> Option<Color32> {
    let v = value.trim();
    if let Some(hex) = v.strip_prefix('#') {
        let hex = hex.trim();
        let byte = |s: &str| u8::from_str_radix(s, 16).ok();
        return match hex.len() {
            3 => Some(Color32::from_rgb(
                byte(&hex[0..1])? * 17,
                byte(&hex[1..2])? * 17,
                byte(&hex[2..3])? * 17,
            )),
            6 | 8 => Some(Color32::from_rgb(
                byte(&hex[0..2])?,
                byte(&hex[2..4])?,
                byte(&hex[4..6])?,
            )),
            _ => None,
        };
    }
    let inner = v
        .strip_prefix("rgb(")
        .or_else(|| v.strip_prefix("rgba("))?;
    let inner = inner.trim_end_matches(')');
    let nums: Vec<&str> = inner.split(',').collect();
    if nums.len() < 3 {
        return None;
    }
    let channel = |s: &str| {
        s.trim()
            .parse::<f32>()
            .ok()
            .map(|x| x.clamp(0.0, 255.0) as u8)
    };
    Some(Color32::from_rgb(
        channel(nums[0])?,
        channel(nums[1])?,
        channel(nums[2])?,
    ))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let [ar, ag, ab, _] = a.to_array();
    let [br, bg, bb, _] = b.to_array();
    let m = |x: u8, y: u8| ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8;
    Color32::from_rgb(m(ar, br), m(ag, bg), m(ab, bb))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSS: &str = r#"
        @define-color bg      #101010;
        @define-color base    #202020;
        @define-color raised  #303030;
        @define-color line    #404040;
        @define-color fg      #eeeeee;
        @define-color dim     #909090;
        @define-color leaf    #1e9be9;
        @define-color moss    #1266b8;
        @define-color amber   #ff8a1f;
        @define-color theme_bg_color @bg;
        @define-color theme_fg_color @fg;
        @define-color theme_base_color @base;
        @define-color theme_selected_bg_color rgba(18, 102, 184, 0.9);
    "#;

    #[test]
    fn parses_gtk_css() {
        let p = Palette::from_css(CSS).expect("palette");
        assert_eq!(p.bg, Color32::from_rgb(0x10, 0x10, 0x10));
        assert_eq!(p.fg, Color32::from_rgb(0xee, 0xee, 0xee));
        assert_eq!(p.base, Color32::from_rgb(0x20, 0x20, 0x20));
        assert_eq!(p.raised, Color32::from_rgb(0x30, 0x30, 0x30));
        assert_eq!(p.moss, Color32::from_rgb(18, 102, 184));
    }

    #[test]
    fn adapts_radius_from_css() {
        let css = "@define-color bg #101010;\nbutton { border-radius: 6px; }\nentry { border-radius: 6px; }\nwindow { border-radius: 12px; }";
        let p = Palette::from_css(css).expect("palette");
        assert_eq!(p.radius, 6);
    }

    #[test]
    fn rejects_empty_css() {
        assert!(Palette::from_css("body { color: red; }").is_none());
    }

    #[test]
    fn parses_hex_forms() {
        assert_eq!(parse_color("#fff"), Some(Color32::from_rgb(255, 255, 255)));
        assert_eq!(parse_color("#11223344"), Some(Color32::from_rgb(0x11, 0x22, 0x33)));
        assert_eq!(parse_color("rgb(1, 2, 3)"), Some(Color32::from_rgb(1, 2, 3)));
        assert_eq!(parse_color("nonsense"), None);
    }

    #[test]
    fn reads_ou_desktop_config() {
        let dir = std::env::temp_dir().join(format!("ou-theme-test-{}", std::process::id()));
        let cfg = dir.join(".config/ou-desktop");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("config.json"),
            r#"{"appearance": {"mode": "night", "theme_day": "OU-Utopia", "theme_night": "Canopy-City-Blue"}}"#,
        )
        .unwrap();
        assert_eq!(ou_desktop_theme_from(&dir).as_deref(), Some("Canopy-City-Blue"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn night_window_wraps_midnight() {
        assert!(in_window(22 * 60, 19 * 60, 6 * 60));
        assert!(in_window(2 * 60, 19 * 60, 6 * 60));
        assert!(!in_window(12 * 60, 19 * 60, 6 * 60));
        assert!(in_window(10 * 60, 8 * 60, 17 * 60));
    }

    #[test]
    fn theme_kind_from_name() {
        assert_eq!(ThemeKind::from_gtk_name("Canopy-City-Blue"), ThemeKind::CanopyCityBlue);
        assert_eq!(ThemeKind::from_gtk_name("Canopy-City"), ThemeKind::CanopyCity);
        assert_eq!(ThemeKind::from_gtk_name("OU-Utopia"), ThemeKind::Utopia);
    }

    #[test]
    fn parses_deployed_ou_theme_when_present() {
        let path = std::path::Path::new("/usr/share/themes/Canopy-City-Blue/gtk-3.0/gtk.css");
        if let Ok(css) = std::fs::read_to_string(path) {
            let p = Palette::from_css(&css).expect("deployed theme parses");
            assert_eq!(p.bg, Color32::from_rgb(0x17, 0x1b, 0x22));
            assert_eq!(p.fg, Color32::from_rgb(0xe4, 0xe9, 0xef));
        }
    }
}

