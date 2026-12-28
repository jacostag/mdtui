# Mdtui Interactive Tutorial

Welcome to the interactive `docs/` sandbox. Open this folder with `mdtui docs` and walk through every feature below.

> [!TIP]
> Press `?` at any time to see the live keybindings overlay.

## 1. Panes, Focus & Scrolling

- Toggle File Explorer sidebar: `Ctrl+b` or `SPC e`
- Toggle Document Outline: `t` or `go`
- Cycle **all open panes**: `Tab` (forward) / `Shift+Tab` (backward)
- Jump left / right between panes: `Ctrl+h` / `Ctrl+l`
- Move cursor to top / middle / bottom of screen without scrolling: `H` / `M` / `L`
- Center viewport on cursor: `zz`
- Jump to next / previous heading: `]]` / `[[` or **`SPC SPC`** (next)

## 2. Headings & Folding

Press `Enter` or `za` on any heading without a link to fold/unfold it. Try:

- `zM` — fold all sections
- `zR` — unfold all sections
- `z1`..`z4` — fold headings at or below level N

### Nested Heading (H3)

Use `t` to open the Outline sidebar, press `Ctrl+l` to focus it, pick a heading with `j`/`k`, and press `Enter` to jump.

#### Deep Heading (H4)

This heading helps verify Outline indentation and `z3` / `z4` folding.

## 3. Links & Hints (`fl`)

Try opening each link type with `Enter`, mouse click, or `fl` (link & heading hints):

- Regular Markdown link (cross-folder): [Links & Navigation Guide](guides/links-and-navigation.md)
- Same-document anchor link: [Jump to Code Block](#5-long-code-block-wrapping)
- Wikilink across folders: [[notes/search-and-folding|Search & Folding Note]]
- External URL: https://github.com/jacostag/mdtui

| Feature | Target | What It Tests |
| --- | --- | --- |
| Cross-folder MD | [Guides](guides/links-and-navigation.md) | Relative link inside a table |
| Search Note | [Search & Folding](notes/search-and-folding.md) | Cross-folder jump + `Ctrl+o` back |
| Anchor | [Images](#4-images--image-links) | Same-file heading slug jump |

## 4. Images & Image Links

Standard inline Markdown image:

![Demo PNG](assets/demo.png)

Regular Markdown link pointing to an image (also renders an inline preview below and opens externally on activation):

Check out the [Sample Preview Image](assets/demo.png).

## 5. Long Code Block Wrapping

When `wrap_lines = true` (default in `config.toml`), long lines inside fenced code blocks wrap cleanly past the line-number gutter:

```rust
fn demonstrate_long_code_block_wrapping_behavior(config_path: &str, max_width: usize) -> String {
    let message = format!("Loading markdown viewer configuration from '{config_path}' with wrap_lines enabled and viewport width capped cleanly at {max_width} columns");
    message
}
```

## 6. Interactive Tasks (4 States)

Move the cursor onto any task below and press **`Enter`** (toggle done/undone) or **`Tab`** (cycle `[ ]` → `[x]` → `[?]` → `[/]`):

- [ ] Undone task
- [x] Done task
- [?] Pending task
- [/] Partial task

Press **`ft`** or **`SPC x`** to open the **virtual tasks view** aggregating tasks across the current directory and subdirectories (enabled by default; disable with `tasks_view_enabled = false` in `config.toml`). Inside the modal: `j`/`k` move, `Enter` toggles done/undone, `Tab` cycles all 4 states, `f` cycles filter (`All` / `Open` / `Done`), `o` jumps to the source file & line.

## 7. Search & History Exercises

- Press `/` and search for `zephyr-beacon` inside [notes/search-and-folding.md](notes/search-and-folding.md).
- Press `Ctrl+o` to return here (position restored when `remember_file_position = true`), then `Ctrl+p` (or `Ctrl+i`) to jump forward again.
- Press `ff` to fuzzy-find Markdown files (defaults to `DIR` scope; press `Tab` or `Ctrl+s` to toggle `DIR ↔ ROOT`).
- Press `fg` to live-grep `zephyr-beacon` across the folder.
- Press `fr` to view recent files.
