# mdtui-yazi

A [Yazi](https://github.com/sxyazi/yazi) previewer plugin that renders Markdown files in Yazi's right-hand preview pane using **`mdtui --preview`**.

## Features

- Renders Markdown with **Mdtui's exact parser, 10 built-in themes, GFM tables, callouts, task lists, YAML frontmatter, and `syntect` code highlighting** (24-bit ANSI).
- Displays the **first local image** found in the Markdown file below the text preview using Yazi's native `ya.image_show()`.
- **Scrollable** via Yazi's standard preview scroll bindings (`J` / `K`).
- **Graceful fallback**: if `mdtui` isn't installed or fails, it falls back cleanly to Yazi's built-in `code` previewer.

## Requirements

- **Yazi** (recent version supporting `cx.tab.preview.skip` & `ya.preview_widget`)
- **`mdtui` v0.1.2+** on your `PATH` (for `--preview` support)

## Install

### Option 1: Symlink from a local clone
```bash
git clone https://github.com/jacostag/mdtui.git
ln -s "$(pwd)/mdtui/mdtui-yazi" ~/.config/yazi/plugins/mdtui.yazi
```

### Option 2: Yazi package manager (`ya pkg`)
```bash
ya pkg add jacostag/mdtui:mdtui-yazi
```

## Configure

Add the rules from [`yazi.toml.example`](yazi.toml.example) to `~/.config/yazi/yazi.toml`:

```toml
[plugin]
prepend_previewers = [
  { url = "*.md", run = "mdtui" },
  { url = "*.markdown", run = "mdtui" },
  { url = "*.mdx", run = "mdtui" },
  { url = "*.mkd", run = "mdtui" },
]
```

### Open Markdown Files with Mdtui

To press `Enter` on a Markdown file in Yazi and open it directly in `mdtui` (keeping `edit` and `reveal` available via `O`), add this to `~/.config/yazi/yazi.toml`:

```toml
[opener]
mdtui = [
  { run = "mdtui %s", desc = "mdtui", for = "unix", block = true },
]

[open]
# Place at the top of `rules` (before `mime = "text/*"`)
rules = [
  { url = "*.{md,markdown,mdx,mkd}", use = [ "mdtui", "edit", "reveal" ] },
  # ...existing rules...
]
```

### Optional Theme Override

By default, `mdtui --preview` uses the theme from `~/.config/mdtui/config.toml`. To override it specifically for Yazi (e.g. to match your Yazi flavor), add this to `~/.config/yazi/init.lua`:

```lua
require("mdtui"):setup({
	theme = "tokyo-night",
})
```

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).
