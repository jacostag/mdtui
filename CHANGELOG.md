# Changelog

All noticeable changes to **Mdtui** are summarized here in plain English.

## v0.1.4 — 2026-12-27
- Harper now highlights spelling and typo errors in **red** and grammar/style suggestions in **amber** (both inline and in the diagnostics list).
- Code blocks are cached so folding, resizing, and searching feel instant on code-heavy files.
- Live content search is faster and smoother thanks to input debouncing and an in-memory file cache.
- Opening piped input in pager mode starts instantly because the search index is only initialized when needed.
- Exploring deep folders is faster with a single-pass directory tree builder.
- Lower idle CPU usage: the screen only redraws when something changes.
- Smaller, faster release binaries (`thin` LTO and stripped symbols) and cleaned up unused code/dependencies.

## v0.1.3 — 2026-12-27
- Added pager mode like `bat`/`cat`/`less`: `-p`/`--pager` opens the built-in viewer with the sidebar closed, `--external-pager` pipes into `$PAGER` (`less -R`), `--paging=auto|always|never`, and `--color=auto|always|never`.
- Added automatic `stdin` reading when Markdown is piped in (`cat README.md | mdtui` or `mdtui -`).
- Short files that fit on one screen print directly to stdout in `--paging=auto` mode.

## v0.1.2 — 2026-12-27
- Added `mdtui --preview` mode to render Markdown as 24-bit ANSI output with custom width, height, scroll, and theme flags.
- Added the `mdtui.yazi/` Yazi previewer plugin (shows the first local image via Yazi and falls back cleanly to Yazi's built-in code previewer).

## v0.1.1 — 2026-12-27
- Added Linux packages for **Debian/Ubuntu** (`.deb`), **Fedora** (`.rpm`), and **Arch Linux** (`.pkg.tar.zst` + `PKGBUILD`) built via `nfpm` in GitHub Actions, alongside `SHA256SUMS.txt`.
- Applied GFM table column alignments, displayed Harper lint categories, and cleaned up compiler warnings.
- Updated `dirs`, `notify`, and `toml` dependencies and switched the release workflow to Node.js 24-compatible actions.

## v0.1.0 — 2026-12-27
- Initial release of Mdtui: Markdown-only file explorer and viewer with Ratatui, `fff-search` fuzzy finding and grep, Kitty graphics & `OSC 66` text sizing, heading folding, 10 built-in themes, optional offline Harper grammar/spell checking, editor launch at the current line, and Linux desktop integration.
