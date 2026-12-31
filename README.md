<p align="center">
  <img src="assets/mdtui-mascot.png" alt="Mdtui mascot — a Ratatui-inspired rat wearing glasses reading paper" width="180" />
</p>

<h1 align="center">Mdtui</h1>

<p align="center">
  <a href="https://github.com/jacostag/mdtui/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/jacostag/mdtui/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="https://github.com/jacostag/mdtui/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/jacostag/mdtui?color=cba6f7" /></a>
  <img alt="Platform: Linux &amp; macOS" src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-a6e3a1" />
  <img alt="Nix Flake" src="https://img.shields.io/badge/Nix-Flake-5277c3?logo=nixos&logoColor=white" />
  <a href="LICENSE"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-89b4fa" /></a>
</p>

<p align="center"><em>A fast terminal Markdown viewer &amp; searcher built in Rust with <strong>Ratatui</strong> and <a href="https://github.com/dmtrKovalenko/fff"><strong>fff-search</strong></a>.</em></p>

<p align="center">
  <a href="#why-mdtui">Why Mdtui</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#features">Features</a> ·
  <a href="#install">Install</a> ·
  <a href="#pager-mode">Pager Mode</a> ·
  <a href="#yazi-previewer-plugin-mdtui-yazi">Yazi</a> ·
  <a href="#keyboard-shortcuts">Shortcuts</a> ·
  <a href="#license">License</a>
</p>

## Why Mdtui

Reading, searching, and navigating a folder full of Markdown notes in a terminal usually means juggling `less`, `grep`, and an editor. **Mdtui** puts a clean Markdown reader, fuzzy finder, document outline, task manager, and offline grammar checker in one fast TUI — with native Kitty scaled headings and inline images when your terminal supports them.

| Tool | Scaled Headings &amp; Images | Fuzzy Find &amp; Grep | Folding &amp; Tasks | Offline Grammar Check |
| :--- | :---: | :---: | :---: | :---: |
| `cat` / `less` | No | No | No | No |
| `bat` / `glow` | No | External tools | No | No |
| Browser preview | Yes | Limited | Limited | Extension required |
| **Mdtui** | **Yes (Kitty OSC 66 &amp; graphics)** | **Yes (`fff-search`)** | **Yes (4-state tasks)** | **Yes (`harper-core`)** |

## Screenshots

<p align="center">
  <img src="assets/demo.gif" alt="Mdtui animated demo" width="820" />
</p>

Real captures running `mdtui docs` inside **Kitty** (default **Catppuccin Mocha** theme):

| Main Viewer (`OSC 66` Headings &amp; Callouts) | Fuzzy Search (`fff-search` + Live Preview) |
| :---: | :---: |
| ![Mdtui Main View](assets/screenshots/main-view.png) | ![Mdtui Fuzzy Search](assets/screenshots/search-modal.png) |

| Virtual Tasks View (`ft` / `SPC x`) | Document Outline &amp; Folding |
| :---: | :---: |
| ![Mdtui Virtual Tasks View](assets/screenshots/tasks-view.png) | ![Mdtui Outline and Folding](assets/screenshots/outline-view.png) |

## Features

- **Markdown-only explorer &amp; viewer**: Opens the current directory or a given path/file (`.md`, `.markdown`, `.mdx`, `.mkd`), respecting `.gitignore` and hiding dotfiles by default (toggle with `.`).
- **Togglable sidebars**: File Explorer (`Ctrl+b` / `SPC e`) and Document Outline (`t` / `go`), with `Tab` / `Shift+Tab` and `Ctrl+h` / `Ctrl+l` pane switching.
- **Fast fuzzy search via [`fff-search`](https://github.com/dmtrKovalenko/fff)**:
  - `ff` — fuzzy find Markdown files
  - `fg` — live content grep across Markdown files
  - `fr` — recent files / frecency history
  - `/` (`n` / `N`) — in-file search with live highlighting
  - `Tab` / `Ctrl+s` inside pickers toggles scope between **DIR** and **ROOT**
- **Kitty Protocols (with graceful fallbacks)**:
  - **Text Sizing (`OSC 66`)**: H1–H6 headings render at configurable scales (`H1=3`, `H2=2`, `H3=2 (3/4)`, `H4–H6=1`) with literal `#` hashes hidden.
  - **Graphics Protocol**: Local PNG/JPEG/WebP, **SVG/SVGZ** (`resvg`, system fonts, transparent background), and **animated GIF** images (Kitty/Ghostty animation with 64-frame / 16 MB cap and static first-frame fallback) render inline, capped to a configurable % of viewport height; unsupported terminals display clean alt-text placeholders.
- **Rich Markdown &amp; Navigation**: GFM tables, nested &amp; 4-state task lists (`[ ]`, `[x]`, `[?]`, `[/]`), syntax-highlighted fenced code blocks (`syntect`) with line wrapping and line numbers, pure-Rust **Unicode Mermaid diagrams** (`flowchart`/`graph`, `sequenceDiagram`; unsupported blocks fall back to `mermaid · raw`), GitHub callouts, YAML frontmatter, clickable links, `fl` link &amp; heading hints, relative `.md` &amp; `[[wikilink]]` navigation, and `Ctrl+o` / `Ctrl+p` (`Ctrl+i`) jump history.
- **Virtual Tasks View (`ft` / `SPC x`)**: Browse tasks across the current folder and subdirectories, filter by `All` / `Open` / `Done` (`f`), jump to any task's source file and line (`o`), toggle done/undone (`Enter`), or cycle all four states (`Tab`) directly in the original files.
- **Text Selection &amp; Copy**: Hold `Shift` and drag for native terminal selection, or use in-app visual mode (`v` / `V`, move with `j`/`k`, copy with `y` / `Enter` via system clipboard with **OSC 52** fallback for SSH/Wayland, `Esc` to cancel). Press `Y` to yank the current section.
- **Hierarchical Folding**: `za` toggle section, `zM` fold all, `zR` unfold all, `z1`–`z4` fold to heading level.
- **Offline Harper Grammar &amp; Spell Checking (`SPC g`)**: Enabled by default via `harper-core` (zero external binary required) with inline underlines, quick-fix writeback (`Enter`), and a persistent user dictionary (`a`).
- **Editor Integration (`e`)**: Launches `config.editor.markdown_editor` → `$EDITOR` → `$VISUAL` → `nvim`/`vim`/`nano` at the current line and auto-reloads on exit.
- **10 Built-in Themes (`SPC t`) + Terminal Theme**: Catppuccin Mocha/Latte, Tokyo Night, Gruvbox Dark, Nord, Dracula, Rosé Pine, One Dark, Solarized Dark/Light, or match your terminal's palette via OSC 4/10/11 (`use_terminal_theme = true` in `config.toml`).

## Install

All precompiled Linux (`x86_64`) and macOS (`arm64` &amp; `x86_64`) releases are published on **[Releases](https://github.com/jacostag/mdtui/releases/latest)** with `SHA256SUMS.txt`. Linux distro packages install `/usr/bin/mdtui`, `mdtui.desktop`, and icons without overriding your default Markdown viewer.

### macOS (Homebrew &amp; Tarballs)

```bash
# Homebrew tap (once published)
brew install jacostag/tap/mdtui

# Or download a prebuilt tarball directly from Releases
# Apple Silicon: mdtui-v0.7.0-aarch64-apple-darwin.tar.gz
# Intel:         mdtui-v0.7.0-x86_64-apple-darwin.tar.gz
```

### AppImage (Portable, Any Distro)

```bash
chmod +x mdtui-0.7.0-x86_64.AppImage
./mdtui-0.7.0-x86_64.AppImage
```

### Nix Flake (`x86_64-linux` &amp; `aarch64-linux`)

```bash
nix run github:jacostag/mdtui
# or enter a development shell:
nix develop github:jacostag/mdtui
```

### Arch Linux / AUR

```bash
# Prebuilt package from Releases
sudo pacman -U ./mdtui-0.7.0-1-x86_64.pkg.tar.zst

# Or build locally with PKGBUILD
cd packaging/arch && makepkg -si
```

Each release also attaches AUR-ready `PKGBUILD` + `.SRCINFO` files for `mdtui` and `mdtui-bin` (`mdtui-0.7.0-aur-pkgbuilds.tar.gz`).

### Fedora (`.rpm`)

```bash
sudo dnf install ./mdtui-0.7.0-1.x86_64.rpm
```

### Debian / Ubuntu (`.deb`)

```bash
sudo apt install ./mdtui_0.7.0_amd64.deb
```

### Generic Tarball (`.tar.gz`)

```bash
tar -xzf mdtui-v0.7.0-x86_64-unknown-linux-gnu.tar.gz
cd mdtui-v0.7.0-x86_64-unknown-linux-gnu
install -Dm755 mdtui ~/.local/bin/mdtui
```

Ensure `~/.local/bin` is on your `PATH`.

### Cargo (from Git)

```bash
cargo install --git https://github.com/jacostag/mdtui
```

### Build from Source

#### Prerequisites (Ubuntu / Debian)
```bash
sudo apt-get update
sudo apt-get install -y build-essential cmake pkg-config libssl-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
```

You also need a current stable Rust toolchain via [rustup](https://rustup.rs/).

```bash
git clone https://github.com/jacostag/mdtui.git
cd mdtui

# Default build (includes offline Harper grammar & spell checking)
cargo build --release --locked

# Build without Harper
cargo build --release --locked --no-default-features

# Install binary
install -Dm755 target/release/mdtui ~/.local/bin/mdtui
```

### Quick Start

```bash
mdtui               # Open current directory
mdtui ./docs        # Open the interactive tutorial folder
mdtui README.md     # Open a single Markdown file (sidebar hidden by default)
```

## Pager Mode

Mdtui can act as a drop-in Markdown pager, `cat`-style printer, or pipe into your existing `$PAGER` (`less -R`).

```bash
mdtui -p README.md                 # Built-in pager (auto-prints if output fits on 1 screen)
mdtui --paging=always -p README.md # Always open the interactive pager
mdtui --external-pager README.md   # Render 24-bit ANSI and pipe into $PAGER
mdtui --paging=never README.md     # Print rendered Markdown straight to stdout
cat README.md | mdtui              # Auto-detects piped stdin
```

Handy shell aliases:

```bash
alias mdcat='mdtui --paging=never'
alias mdless='mdtui --external-pager'
alias mdp='mdtui -p'
```

## Yazi Previewer Plugin (`mdtui-yazi`)

Use Mdtui's renderer inside [Yazi](https://github.com/sxyazi/yazi)'s right-hand preview pane (with first-local-image preview via `ya.image_show()` and automatic fallback to Yazi's built-in `code` previewer):

```bash
ya pkg add jacostag/mdtui:mdtui-yazi
```

See [`mdtui-yazi/README.md`](mdtui-yazi/README.md) for `yazi.toml` previewer and opener setup.

## Set Mdtui as Default for Markdown Files (Linux)

This repository includes `packaging/mdtui.desktop`, icons under `assets/icons/`, and a helper script:

```bash
./scripts/set-default-md.sh          # Register mdtui for text/markdown & text/x-markdown
./scripts/set-default-md.sh --unset  # Revert and remove desktop entry/icons
```

## Configuration

Copy [`config.example.toml`](config.example.toml) to `~/.config/mdtui/config.toml` (Linux) or `~/Library/Application Support/mdtui/config.toml` (macOS) to customize themes, color overrides, status bar segments, cursor highlights, Kitty protocol overrides, heading scales, Harper dialect/dictionary, keybindings, and your Markdown editor.

Changes to `config.toml` reload automatically when saved — or press `SPC r` to reload manually without restarting `mdtui`.

## Keyboard Shortcuts

| Action | Default |
| --- | --- |
| Move cursor down / up | `j`/`k` (or `↓`/`↑`) |
| Scroll viewport down / up | `Ctrl+e` / `Ctrl+y` |
| Half-page scroll / top / bottom | `Ctrl+d`/`Ctrl+u`, `gg`/`G` |
| Next / previous header | `]]` / `[[` (`SPC SPC` next) |
| Center cursor on screen | `zz` |
| Move cursor to top / middle / bottom | `H` / `M` / `L` |
| Switch pane focus left / right / cycle | `Ctrl+h` / `Ctrl+l` / `Tab` / `Shift+Tab` |
| Follow link / toggle fold / toggle task | `Enter` or click (`Tab` cycles 4 task states) |
| Link &amp; heading hints (URL / `.md` / `[[wikilink]]`) | `fl` |
| Jump history back / forward | `Ctrl+o` / `Ctrl+p` (`Ctrl+i`) |
| Toggle file explorer sidebar | `Ctrl+b` / `SPC e` (`l` keeps open, `Enter` autoclose) |
| Toggle document outline | `t` / `go` (`Ctrl+l` focus, `Enter` jump) |
| Toggle dotfiles in explorer | `.` |
| Fold section / all / unfold / level | `za` / `zM` / `zR` / `z1`–`z4` |
| Fuzzy find files / grep / recent (`fff`) | `ff` / `fg` / `fr` |
| Virtual tasks view (current dir + subdirs) | `ft` / `SPC x` |
| Search in file / next / previous | `/` / `n` / `N` |
| Toggle search scope (DIR ↔ ROOT) | `Tab` / `Ctrl+s` |
| Visual select / line-select &amp; copy | `v` / `V`, `y` (or `Shift+drag`) |
| Yank current section to clipboard | `Y` |
| Toggle Harper diagnostics &amp; quick-fix | `SPC g` |
| Reload `config.toml` | `SPC r` |
| Open in editor at current line | `e` |
| Live theme picker | `SPC t` |
| Help overlay / quit | `?` / `q` |

## License

Mdtui is free software licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE) for full details.
