# Changelog

All noticeable changes to **Mdtui** are summarized here in plain English.

## [v0.7.0] - 2026-12-31
- **Packaging & Nix fixes**: Fixed Nix flake dependencies (`zlib`, `zstd`, `libgit2` with `pkg-config`), replaced deprecated `gcc-libs` with `libgcc` across Arch/AUR/`nfpm` packages, added `zlib1g` to Debian dependencies, and set `options=('!lto' '!debug')` in source PKGBUILDs to prevent GCC LTO link failures and empty `mdtui-debug` packages.
- **Library crate & expanded tests**: Added `src/lib.rs`, expanded unit test coverage across all modules, and added zero-dependency CLI integration tests (`tests/cli_smoke.rs`) including an interactive PTY TUI smoke test.
- **Module cleanup**: Split `src/app.rs`, `src/markdown.rs`, and `src/ui.rs` into focused submodule directories and resolved all Clippy warnings.
- **Faster CI & release workflows**: Migrated actions to SHA-pinned Node 24 versions, split `dev` and `release` Cargo caches, enabled parallel macOS release dispatch, added `dry_run` support to release workflows, added `scripts/check-versions.sh`, and added fast Nix/Arch packaging verification (`verify-packaging.yml`).

## [v0.6.0] - 2026-12-29
- **Terminal theme via OSC 4, 10, and 11**: Added `use_terminal_theme = false` in `config.toml` to query your terminal's foreground, background, and ANSI 0–15 palette once at startup (interactive TUI only, zero new deps). Automatically detects light/dark backgrounds, derives UI shades, falls back to `config.theme` when unsupported or for missing ANSI slots, keeps `theme_overrides`, and respects `--theme` and theme picker selections.
- **Unicode Mermaid diagrams**: Added a pure-Rust renderer for fenced `mermaid` blocks (`flowchart` / `graph` in `TD`/`TB`/`BT`/`LR`/`RL` and `sequenceDiagram`) styled with the active theme in both TUI and `--preview`/pager modes. Controlled with `render_mermaid = true`; unsupported or unparseable blocks fall back to raw highlighted code (`mermaid · raw`).
- **SVG visualization**: Added pure-Rust SVG/SVGZ rasterization via `resvg` (system fonts, transparent background, capped at 1024px wide) through the existing image pipeline when `kitty.images` is enabled.
- **Animated GIF support**: Added Kitty graphics protocol animation playback for multi-frame GIFs (capped at 64 frames / 16 MB decoded, minimum 20ms delay), falling back cleanly to the static first frame on single-frame GIFs, oversized animations, or terminals without Kitty/Ghostty animation support.

## [v0.5.0] - 2026-12-29
- **Real keybinding remapping**: `[keybindings]` in `config.toml` now drives actual input dispatch in `mdtui` (not just the `?` help overlay), including single keys, `Ctrl+` chords, `SPC` sequences, two-key prefixes, and `z1..z4` ranges.
- **Live config hot-reload**: Saving `config.toml` reloads themes, Kitty settings, and keybindings automatically without restarting; you can also reload manually with `SPC r`.
- **macOS support & automated Homebrew tap**: Replaced hardcoded `xdg-open` calls with a cross-platform opener (`open` on macOS, `xdg-open` on Linux), added GitHub Actions release builds for Apple Silicon (`aarch64-apple-darwin`) and Intel (`x86_64-apple-darwin`), and added an optional `homebrew-tap` job to update `jacostag/homebrew-tap`.
- **Automated AUR publishing**: Added an optional `aur-publish` release job (gated on `AUR_SSH_PRIVATE_KEY`) to push `mdtui` and `mdtui-bin` PKGBUILDs and `.SRCINFO` to AUR.
- **Animated demo GIF**: Added `assets/demo.tape` and recorded `assets/demo.gif` with `vhs`.

## [v0.4.1] - 2026-12-29
- **Hybrid text selection & copy**: Added Vim-style visual selection (`v` / `V`) in the viewer with `y` / `Enter` copy via system clipboard and an **OSC 52** fallback for SSH/headless Wayland terminals (`Esc` clears). Native `Shift+drag` terminal selection also works immediately.
- **More Linux packaging & Nix**: Added **AppImage** builds (`packaging/appimage/build-appimage.sh`), a **Nix flake** (`flake.nix` for `x86_64-linux` and `aarch64-linux`), and AUR-ready `PKGBUILD` + `.SRCINFO` templates for both `mdtui` and `mdtui-bin`.
- **CI, templates & Dependabot**: Added `.github/workflows/ci.yml` (`actionlint`, `shellcheck`, YAML validation, `cargo test --locked`, `cargo clippy`), `.github/dependabot.yml`, and GitHub issue templates.
- **Tag-triggered immutable releases**: Updated `.github/workflows/release.yml` to run on `v*.*.*` tags with `CHANGELOG.md` boundary extraction, AppImage, AUR PKGBUILDs tarball, and relative `SHA256SUMS.txt`.
- **README, screenshots & config fixes**: Replaced mockup previews with live Kitty captures of `docs/`, redesigned `README.md` with install commands for every target, normalized `CHANGELOG.md` headings (and added the missing `v0.3.0` entry), and fixed `toggle_outline` in `config.example.toml` (`"t / go"`).

## [v0.4.0] - 2026-12-28
- **Virtual Tasks View (`ft` / `SPC x`)**: Browse all tasks across the current folder and subdirectories in one modal, filter by `All` / `Open` / `Done` (`f`), jump to any task's source file and line (`o`), toggle done/undone (`Enter`), or cycle all four states (`Tab`) directly in the original Markdown files. Configurable with `tasks_view_enabled = true`.
- **4-state task checkboxes**: Support for undone (`[ ]`), done (`[x]`), pending (`[?]`), and partial (`[/]`) tasks, toggleable directly from the main viewer and saved to disk.
- **Navigation & pane fixes**:
  - `Tab` / `Shift+Tab` now cycles through all open panes (Sidebar, Viewer, Outline).
  - `Ctrl+h` / `Ctrl+l` switches panes left and right; `l` in the sidebar opens files while keeping the sidebar open (`Enter` autocloses).
  - Added `H` / `M` / `L` to jump cursor to the top, middle, or bottom of the screen, and `SPC SPC` to jump to the next heading.
  - Added `Ctrl+p` for jump forward alongside `Ctrl+i` (fixing terminals where `Ctrl+i` equals `Tab`).
  - Jump history (`Ctrl+o` / `Ctrl+p`) now remembers exact file and line/cursor positions for same-file anchors, code blocks, and cross-folder jumps.
  - Added `remember_file_position = true` to restore last scroll/cursor positions when reopening files.
  - Opening a single Markdown file directly hides the file explorer sidebar by default.
  - Outline no longer resets to the top while scrolling between headings.
- **Links & images**:
  - Regular Markdown links inside tables now highlight and activate properly.
  - Relative `[[../path/to/note]]` wikilinks, split `[[wikilinks]]`, `file://` URLs, angle-bracket `<paths with spaces>`, `%20` percent-encoding, and case-insensitive fallbacks now resolve cleanly.
  - Non-Markdown text/code links open in your configured `$EDITOR`; PDFs/images/binaries open via `xdg-open`.
  - `fl` link hints now also target document headings and stay legible over scaled Kitty headings.
  - Local `[text](image.png)` links render inline image previews in paragraphs, lists, blockquotes, and tables.
  - Better image fallback when terminal protocol detection fails.
- **Rendering & polish**:
  - Matching background color across Sidebar, Viewer, and Outline, plus synchronized Kitty updates to prevent artifacts when toggling panes or moving around.
  - Literal `#` hashes are now hidden on H4–H6 headings in Kitty mode.
  - Added `wrap_lines = true` to wrap long lines inside fenced code blocks with aligned borders and continuation gutters.
  - Removed the `y` (yank code block) shortcut (`Y` still yanks the current section).
  - `fff` search (`ff` / `fg` / `fr`) now defaults to `DIR` scope.
  - Documented `[keybindings]` defaults in `config.example.toml` and added an interactive `docs/` tutorial folder.
  - Renamed the Yazi plugin directory to kebab-case `mdtui-yazi/` for `ya pkg` compatibility.
  - Faster local builds (`mold` example config and dev dependency optimization) and tighter release binaries (`opt-level = 3`, `lto = "fat"`, `panic = "abort"`).

## [v0.3.0] - 2026-12-28
- Added clickable links and `fl` link hints across the Markdown viewer.
- Improved sidebar focus, auto-close behavior, and clean terminal redraws.
- Added configurable `[statusbar]` segments and `[cursor]` indicator/highlight options.
- Expanded Vim navigation shortcuts.

## [v0.2.0] - 2026-12-27
- Rounded borders across all panes and modals for a cleaner, sharper look.
- Added horizontal reading padding and an optional centered max reading width (`max_reading_width = 96`).
- Paragraphs, list items, and blockquotes now word-wrap cleanly with hanging indents.
- Added a subtle vertical scrollbar on the viewer edge and scroll percentage (`42% · L12`) in the status bar.
- Redesigned the status bar with color-coded segments (theme pill, red Harper error count, amber suggestion count, muted protocol badge) that truncate the status message first on narrow terminals.
- Cleaner Kitty `OSC 66` headings (literal `#` hashes are hidden when scaled up; the collapse chevron stays).
- Callout blocks (`[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`) now have softly tinted backgrounds, and fenced code blocks show optional line numbers (`show_code_line_numbers = true`).
- Added mouse support: scroll wheel inside panes/modals, click files in the sidebar, click headings in the outline, and click links in the viewer.
- Harper now underlines only the flagged word or phrase instead of the whole paragraph (red for spelling/typos, amber for grammar/style).
- Added a visible active-line gutter marker (`▍`) so folding, opening links, and yanking target the row you expect.
- The Outline drawer now automatically follows your scroll position.
- Search modals (`ff`/`fg`) now show a live Markdown preview on the right on wide terminals, plus bottom-border key hints and `Ctrl+j`/`Ctrl+k`/`Ctrl+n`/`Ctrl+p` navigation.
- In-file search (`/`) now highlights matches live as you type with a match count (`3/12`), and `Esc` restores your previous view.
- Added a centered welcome card with quick-start shortcuts when no Markdown file is open.

## [v0.1.4] - 2026-12-27
- Harper now highlights spelling and typo errors in **red** and grammar/style suggestions in **amber** (both inline and in the diagnostics list).
- Code blocks are cached so folding, resizing, and searching feel instant on code-heavy files.
- Live content search is faster and smoother thanks to input debouncing and an in-memory file cache.
- Opening piped input in pager mode starts instantly because the search index is only initialized when needed.
- Exploring deep folders is faster with a single-pass directory tree builder.
- Lower idle CPU usage: the screen only redraws when something changes.
- Smaller, faster release binaries (`thin` LTO and stripped symbols) and cleaned up unused code/dependencies.

## [v0.1.3] - 2026-12-27
- Added pager mode like `bat`/`cat`/`less`: `-p`/`--pager` opens the built-in viewer with the sidebar closed, `--external-pager` pipes into `$PAGER` (`less -R`), `--paging=auto|always|never`, and `--color=auto|always|never`.
- Added automatic `stdin` reading when Markdown is piped in (`cat README.md | mdtui` or `mdtui -`).
- Short files that fit on one screen print directly to stdout in `--paging=auto` mode.

## [v0.1.2] - 2026-12-27
- Added `mdtui --preview` mode to render Markdown as 24-bit ANSI output with custom width, height, scroll, and theme flags.
- Added the `mdtui.yazi/` Yazi previewer plugin (shows the first local image via Yazi and falls back cleanly to Yazi's built-in code previewer).

## [v0.1.1] - 2026-12-27
- Added Linux packages for **Debian/Ubuntu** (`.deb`), **Fedora** (`.rpm`), and **Arch Linux** (`.pkg.tar.zst` + `PKGBUILD`) built via `nfpm` in GitHub Actions, alongside `SHA256SUMS.txt`.
- Applied GFM table column alignments, displayed Harper lint categories, and cleaned up compiler warnings.
- Updated `dirs`, `notify`, and `toml` dependencies and switched the release workflow to Node.js 24-compatible actions.

## [v0.1.0] - 2026-12-27
- Initial release of Mdtui: Markdown-only file explorer and viewer with Ratatui, `fff-search` fuzzy finding and grep, Kitty graphics & `OSC 66` text sizing, heading folding, 10 built-in themes, optional offline Harper grammar/spell checking, editor launch at the current line, and Linux desktop integration.
