# OU Terminal

A lightweight terminal for **OU Linux**, written in Rust.

Part of the OU Desktop family: the app reads the deployed GTK theme and paints
itself with the OU palette, so it matches OU Utopia / Canopy City / Canopy
City Blue automatically.

## Features

- Real PTY shell (`portable-pty`) with a VT/ANSI parser (`vte`)
- 16/256-colour and truecolor, bold, underline, inverse
- Wide (CJK) characters, scrollback history, alternate screen
- Bracketed paste, application cursor keys, mouse-wheel history
- Resizable grid with the PTY kept in sync
- Multiple tabs: `Ctrl+Shift+T` new, `Ctrl+Shift+W` close, `Ctrl+Tab` cycle
- Pure black terminal background, OU-themed chrome
- Copy the visible text, clear, font size control
- No GTK development packages needed - egui/eframe only

## Build

```bash
cargo build --release
./target/release/ou-terminal
```

## Package

```bash
./packaging/package-deb.sh
# -> dist/ou-terminal_0.0.1_amd64.deb
sudo apt install ./dist/ou-terminal_0.0.1_amd64.deb
```

## Dependencies

Runtime: X11 (or Wayland), OpenGL, `libxkbcommon`, a shell.

## License

MIT - see [LICENSE](LICENSE).
