# Changelog

All noticeable changes to **Mdtui** are summarized here in plain English.

## v0.2.0 — 2026-12-27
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
