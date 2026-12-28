<div align="center">
  <img src="assets/mdtui-mascot.png" alt="Mdtui mascot — a Ratatui-inspired rat wearing glasses reading paper" width="220" />
  <h1>Mdtui</h1>
  <p>A fast terminal Markdown viewer & searcher built in Rust with <strong>Ratatui</strong> and <a href="https://github.com/dmtrKovalenko/fff"><strong>fff-search</strong></a>.</p>

  <p>
    <a href="https://github.com/jacostag/mdtui/releases/latest"><img src="https://img.shields.io/github/v/release/jacostag/mdtui?style=flat-square&color=cba6f7" alt="Latest Release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-89b4fa?style=flat-square" alt="License: GPL-3.0-or-later" /></a>
    <img src="https://img.shields.io/badge/platform-Linux%20x86__64-a6e3a1?style=flat-square" alt="Platform: Linux x86_64" />
  </p>
</div>

---

## Preview Mockups

> **Note:** The images below are illustrative UI preview mockups matching Mdtui's default **Catppuccin Mocha** theme and layout. They will be replaced with live Kitty terminal captures once the release binary is built and run locally.

| Main Viewer & File Explorer | Fuzzy Search (`fff-search`) |
| :---: | :---: |
| ![Mdtui Main View Mockup](assets/screenshots/main-view.png) | ![Mdtui Fuzzy Search Mockup](assets/screenshots/search-modal.png) |

## Features

- **Markdown-only explorer & viewer**: Opens the current directory or a given path/file (`.md`, `.markdown`, `.mdx`, `.mkd`), respecting `.gitignore` and hiding dotfiles by default (toggle with `.`).
- **Togglable sidebars**: File Explorer (`Ctrl+b` / `SPC e`) and Document Outline (`t` / `go`).
- **Fast fuzzy search via [`fff-search`](https://github.com/dmtrKovalenko/fff)**:
  - `ff` — fuzzy find Markdown files
  - `fg` — live content grep across Markdown files
  - `fr` — recent files / frecency history
  - `/` (`n` / `N`) — in-file search
  - `Tab` / `Ctrl+s` inside pickers toggles scope between **DIR** (current folder) and **ROOT**
- **Kitty Protocols (with graceful fallbacks)**:
  - **Text Sizing Protocol (`OSC 66`)**: H1–H6 headings render at configurable scales (`H1=3`, `H2=2`, `H3=2 (3/4)`, `H4–H6=1`) and colors. Ratatui reserves exact row height so scrolling stays accurate, and a post-frame overlay pass emits `OSC 66`.
  - **Graphics Protocol**: Local images render inline via `ratatui-image`, capped to a configurable % of viewport height; remote URLs and unsupported terminals display clean alt-text placeholders.
- **Rich Markdown**: GFM tables, ordered/unordered/nested & task lists, syntax-highlighted fenced code blocks (`syntect`), blockquotes, GitHub alerts (`[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`), YAML frontmatter, and in-app relative `.md` link navigation (`Enter`, `Ctrl+o` / `Ctrl+i` jump history).
- **Hierarchical Folding**: `za` toggle section, `zM` fold all, `zR` unfold all, `z1`–`z4` fold to heading level (in-memory per file for the session).
- **Optional Harper Grammar & Spell Checking (`SPC g`)**: Enabled by default via `harper-core` (offline, zero external binary required). Runs asynchronously, highlights lines inline, and opens a diagnostics drawer with quick-fix writeback (`Enter`) and persistent user dictionary (`a`).
- **Editor Integration (`e`)**: Suspends the TUI, launches `config.editor.markdown_editor` → `$EDITOR` → `$VISUAL` → `nvim`/`vim`/`nano` at the current line, and auto-reloads on exit.
- **10 Built-in Themes** with live theme picker (`SPC t`): Catppuccin Mocha/Latte, Tokyo Night, Gruvbox Dark, Nord, Dracula, Rosé Pine, One Dark, Solarized Dark/Light.
- **Live Extras**: File watching auto-reload (`notify`), clipboard yank (`y` code block, `Y` section), reading stats in status bar, and live `?` help overlay generated from your active config.

## Install from Release (Linux x86_64)

Download the latest packages from [Releases](https://github.com/jacostag/mdtui/releases/latest) (all packages install `/usr/bin/mdtui`, `mdtui.desktop`, and icons without overriding your default Markdown viewer):

### Debian / Ubuntu (`.deb`)
```bash
sudo apt install ./mdtui_0.2.0_amd64.deb
```

### Fedora (`.rpm`)
```bash
sudo dnf install ./mdtui-0.2.0-1.x86_64.rpm
```

### Arch Linux (`.pkg.tar.zst` or `PKGBUILD`)
```bash
# Prebuilt package
sudo pacman -U ./mdtui-0.2.0-1-x86_64.pkg.tar.zst

# Or build locally with PKGBUILD
cd packaging/arch && makepkg -si
```

### Generic tarball (`.tar.gz`)
```bash
tar -xzf mdtui-v0.2.0-x86_64-unknown-linux-gnu.tar.gz
cd mdtui-v0.2.0-x86_64-unknown-linux-gnu
install -Dm755 mdtui ~/.local/bin/mdtui
```

Ensure `~/.local/bin` is on your `PATH`.

## Pager Mode (`bat` / `cat` / `less` style)

Mdtui can act as a drop-in Markdown pager, `cat`-style printer, or pipe into your existing `$PAGER` (`less -R`).

### Built-in TUI Pager
Opens with the file explorer sidebar closed while keeping folding, in-file search (`/`), themes, and Kitty OSC 66/images active. By default (`--paging=auto`), files that fit on a single screen print straight to stdout and exit (like `less -RF`).

```bash
mdtui -p README.md                 # Built-in pager (auto-prints if output fits on 1 screen)
mdtui --paging=always -p README.md # Always open the interactive pager, even for short files
mdtui -p --theme tokyo-night NOTES.md
```

### External Pager (`$PAGER` / `less -R`)
Renders 24-bit ANSI Markdown and pipes it to `$PAGER` (falling back to `less -R`):

```bash
mdtui --external-pager README.md
PAGER="less -R -N" mdtui --external-pager docs/guide.md
```

### `cat`-Style Output & Pipes
```bash
mdtui --paging=never README.md                # Print rendered Markdown straight to stdout
mdtui --paging=never --width 100 README.md    # Override wrap/table width
mdtui --paging=never --color=never README.md  # Plain text without ANSI escape codes
mdtui --paging=never --color=always README.md | head -n 40
```

### Reading from `stdin`
```bash
cat README.md | mdtui                         # Auto-detects piped stdin
curl -s https://example.com/doc.md | mdtui -p # Explicit pager on piped input
mdtui - < README.md                           # Explicit '-' stdin marker
```

### Handy Shell Aliases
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

See [`mdtui-yazi/README.md`](mdtui-yazi/README.md) for `yazi.toml` setup and optional theme override instructions. You can also use `mdtui --preview README.md --width 80` directly in pipes or scripts.

## Build from Source

### Prerequisites (Ubuntu / Debian)
```bash
sudo apt-get update
sudo apt-get install -y build-essential cmake pkg-config libssl-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
```

You also need a current stable Rust toolchain via [rustup](https://rustup.rs/).

### Build
```bash
git clone https://github.com/jacostag/mdtui.git
cd mdtui

# Default build (includes offline Harper grammar & spell checking)
cargo build --release

# Build without Harper
cargo build --release --no-default-features

# Install binary
install -Dm755 target/release/mdtui ~/.local/bin/mdtui
```

### Run
```bash
mdtui               # Open current directory
mdtui ./docs        # Open a folder
mdtui README.md     # Open a single Markdown file
```

## Set Mdtui as Default for Markdown Files (Linux)

This repository includes an XDG desktop entry (`packaging/mdtui.desktop`), 256×256 and 64×64 PNG app icons (`assets/icons/`), and a helper script:

```bash
# Install .desktop + icons and run xdg-mime default
./scripts/set-default-md.sh

# To revert / remove the desktop entry and icons
./scripts/set-default-md.sh --unset
```

This registers `mdtui.desktop` for `text/markdown` and `text/x-markdown` MIME types under `~/.local/share/applications/` and installs the icon under `~/.local/share/icons/hicolor/`.

## Configuration

Copy [`config.example.toml`](config.example.toml) to `~/.config/mdtui/config.toml` to customize themes, color overrides, keybindings, Kitty protocol overrides, heading scales, Harper dialect/dictionary, and your Markdown editor.

## Keyboard Shortcuts

| Action | Default |
| --- | --- |
| Move cursor down / up | `j`/`k` (or `↓`/`↑`) |
| Scroll viewport down / up | `Ctrl+e` / `Ctrl+y` |
| Half-page scroll / top / bottom | `Ctrl+d`/`Ctrl+u`, `gg`/`G` |
| Next / previous header | `]]` / `[[` (`SPC SPC` next) |
| Center cursor on screen | `zz` |
| Move cursor to top / middle / bottom | `H` / `M` / `L` |
| Switch pane focus left / right | `Ctrl+h` / `Ctrl+l` |
| Follow link / toggle heading fold | `Enter` or click |
| Link & heading hints (URL / `.md` / `[[wikilink]]`) | `fl` |
| Jump history back / forward | `Ctrl+o` / `Ctrl+p` (`Ctrl+i`) |
| Toggle file explorer sidebar | `Ctrl+b` / `SPC e` (`l` keeps open, `Enter` autoclose) |
| Toggle document outline | `t` / `go` (`Ctrl+l` focus, `Enter` jump) |
| Toggle dotfiles in explorer | `.` |
| Fold section / all / unfold / level | `za` / `zM` / `zR` / `z1`–`z4` |
| Fuzzy find files / grep / recent (`fff`) | `ff` / `fg` / `fr` |
| Virtual tasks view (current dir + subdirs) | `ft` / `SPC x` |
| Search in file / next / previous | `/` / `n` / `N` |
| Toggle search scope (DIR ↔ ROOT) | `Tab` / `Ctrl+s` |
| Toggle Harper diagnostics & quick-fix | `SPC g` |
| Open in editor at current line | `e` |
| Yank current section to clipboard | `Y` |
| Live theme picker | `SPC t` |
| Help overlay / quit | `?` / `q` |

## License

Mdtui is free software licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE) for full details.
