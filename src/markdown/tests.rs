use super::parser::*;
use super::render::*;
use super::*;
use crate::config::KittyConfig;

#[test]
fn wrap_styled_line_preserves_words_and_indent() {
    let spans = vec![Span::styled(
        "• hello world from mdtui wrapping test",
        Style::default().fg(Color::White),
    )];
    let wrapped = wrap_styled_line(spans, 20, "  ");
    assert!(wrapped.len() >= 2);
    assert!(line_plain_text(&wrapped[0]).chars().count() <= 20);
    assert!(line_plain_text(&wrapped[1]).starts_with("  "));
    assert!(line_plain_text(&wrapped[1]).chars().count() <= 20);
}

#[test]
fn osc66_headings_omit_literal_hashes() {
    let doc = ParsedDocument::parse(PathBuf::from("t.md"), "# Title\n".to_string());
    let theme = Theme::catppuccin_mocha();
    let scales = KittyConfig::default().heading_scales;
    let mut cache = HashMap::new();

    let scaled = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        true,
        false,
        0,
        80,
        None,
        &[],
        &mut cache,
        true,
        true,
        true,
    );
    assert!(scaled[0].plain_text.contains("Title"));
    assert!(!scaled[0].plain_text.contains('#'));

    let fallback = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        false,
        false,
        0,
        80,
        None,
        &[],
        &mut cache,
        true,
        true,
        true,
    );
    assert!(fallback[0].plain_text.contains("# Title"));
}

#[test]
fn word_level_harper_underlines_only_flagged_word() {
    let theme = Theme::catppuccin_mocha();
    let runs = vec![StyledRun {
        text: "This is a teh test".to_string(),
        bold: false,
        italic: false,
        strikethrough: false,
        code: false,
        link: None,
    }];
    // Flag "teh" (cols 10..13) as a Spelling error (red).
    let (line, _, _, _) = runs_to_line_with_spans(&runs, &theme, &[(10, 13, true)], "");
    assert_eq!(line.spans.len(), 3);
    assert_eq!(line.spans[0].content, "This is a ");
    assert!(
        !line.spans[0]
            .style
            .add_modifier
            .contains(Modifier::UNDERLINED)
    );
    assert_eq!(line.spans[1].content, "teh");
    assert!(
        line.spans[1]
            .style
            .add_modifier
            .contains(Modifier::UNDERLINED)
    );
    assert_eq!(line.spans[1].style.underline_color, Some(theme.lint_error));
    assert_eq!(line.spans[2].content, " test");
    assert!(
        !line.spans[2]
            .style
            .add_modifier
            .contains(Modifier::UNDERLINED)
    );
}

#[test]
fn expand_inline_links_detects_wikilinks_and_bare_urls() {
    let runs = vec![
        StyledRun {
            text: "See [[Notes/Home|Home Page]] and https://example.com.".to_string(),
            bold: false,
            italic: false,
            strikethrough: false,
            code: false,
            link: None,
        },
        StyledRun {
            text: "[[NotALink]]".to_string(),
            bold: false,
            italic: false,
            strikethrough: false,
            code: true,
            link: None,
        },
    ];
    let expanded = expand_inline_links(&runs);
    let links: Vec<(&str, &str)> = expanded
        .iter()
        .filter_map(|r| Some((r.text.as_str(), r.link.as_deref()?)))
        .collect();
    assert_eq!(
        links,
        vec![
            ("Home Page", "wikilink:Notes/Home"),
            ("https://example.com", "https://example.com"),
        ]
    );
}

#[test]
fn code_line_numbers_toggle() {
    let doc = ParsedDocument::parse(
        PathBuf::from("t.md"),
        "```rust\nfn main() {}\nlet x = 1;\n```\n".to_string(),
    );
    let theme = Theme::catppuccin_mocha();
    let scales = KittyConfig::default().heading_scales;
    let mut cache = HashMap::new();

    let with_nums = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        false,
        false,
        0,
        80,
        None,
        &[],
        &mut cache,
        true,
        true,
        true,
    );
    assert!(with_nums.iter().any(|r| r.plain_text.contains("│ 1 │")));

    let no_nums = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        false,
        false,
        0,
        80,
        None,
        &[],
        &mut cache,
        false,
        true,
        true,
    );
    assert!(no_nums.iter().all(|r| !r.plain_text.contains("│ 1 │")));
}

#[test]
fn table_preserves_markdown_links_and_spans() {
    let doc = ParsedDocument::parse(
        PathBuf::from("t.md"),
        "| Name | Target |\n| --- | --- |\n| Docs | [Guide](./guide.md) |\n".to_string(),
    );
    let theme = Theme::catppuccin_mocha();
    let scales = KittyConfig::default().heading_scales;
    let mut cache = HashMap::new();
    let rows = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        false,
        false,
        0,
        80,
        None,
        &[],
        &mut cache,
        false,
        true,
        true,
    );
    let link_row = rows
        .iter()
        .find(|r| r.plain_text.contains("Guide"))
        .expect("table row rendered");
    assert_eq!(link_row.links, vec!["./guide.md"]);
    assert_eq!(link_row.link_spans.len(), 1);
    assert_eq!(link_row.link_spans[0].target, "./guide.md");
}

#[test]
fn expand_inline_links_merges_split_wikilink_runs() {
    let mk = |t: &str| StyledRun {
        text: t.to_string(),
        bold: false,
        italic: false,
        strikethrough: false,
        code: false,
        link: None,
    };
    let runs = vec![
        mk("Read "),
        mk("["),
        mk("["),
        mk("notes/amet|Amet Note"),
        mk("]"),
        mk("]"),
        mk(" now."),
    ];
    let expanded = expand_inline_links(&runs);
    let links: Vec<(&str, &str)> = expanded
        .iter()
        .filter_map(|r| Some((r.text.as_str(), r.link.as_deref()?)))
        .collect();
    assert_eq!(links, vec![("Amet Note", "wikilink:notes/amet")]);
}

#[test]
fn resolve_local_image_handles_file_scheme_and_percent_encoding() {
    let base = Path::new("/tmp/docs");
    assert_eq!(
        resolve_local_image(Some(base), "img/my%20pic.png"),
        Some(PathBuf::from("/tmp/docs/img/my pic.png"))
    );
    assert_eq!(
        resolve_local_image(Some(base), "file:///tmp/abs%20img.png"),
        Some(PathBuf::from("/tmp/abs img.png"))
    );
    assert_eq!(
        resolve_local_image(Some(base), "<img/with space.png>"),
        Some(PathBuf::from("/tmp/docs/img/with space.png"))
    );
    assert_eq!(
        resolve_local_image(Some(base), "https://example.com/a.png"),
        None
    );
}

#[test]
fn code_block_wraps_long_lines_when_enabled() {
    let long = "let x = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\";";
    let doc = ParsedDocument::parse(PathBuf::from("t.md"), format!("```rust\n{long}\n```\n"));
    let theme = Theme::catppuccin_mocha();
    let scales = KittyConfig::default().heading_scales;
    let mut cache = HashMap::new();

    let wrapped = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        false,
        false,
        0,
        40,
        None,
        &[],
        &mut cache,
        true,
        true,
        true,
    );
    let unwrapped = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &scales,
        false,
        false,
        0,
        40,
        None,
        &[],
        &mut cache,
        true,
        false,
        true,
    );
    assert!(wrapped.len() > unwrapped.len());
    let cont = wrapped
        .iter()
        .find(|r| r.plain_text.starts_with("│   │ "))
        .expect("wrapped continuation line keeps gutter");
    assert_eq!(cont.line.spans[0].style.bg, Some(theme.code_bg));
}

#[test]
fn custom_task_markers_parse_pending_and_partial() {
    let doc = ParsedDocument::parse(
        PathBuf::from("tasks.md"),
        "- [ ] undone\n- [x] done\n- [?] pending\n- [/] partial\n".to_string(),
    );
    let states: Vec<char> = doc
        .blocks
        .iter()
        .filter_map(|b| match b {
            DocBlock::ListItem { task: Some(c), .. } => Some(*c),
            _ => None,
        })
        .collect();
    assert_eq!(states, vec![' ', 'x', '?', '/']);
}

#[test]
fn linked_image_emits_inline_preview_block() {
    let doc = ParsedDocument::parse(
        PathBuf::from("/tmp/docs/index.md"),
        "See [Sample Image](assets/demo.png) for details.\n\n\
         > Quoted [Quote Image](assets/quote.jpg)\n\n\
         | Col |\n| --- |\n| [Table Image](assets/table.webp) |\n"
            .to_string(),
    );
    let imgs: Vec<(&str, &str)> = doc
        .blocks
        .iter()
        .filter_map(|b| match b {
            DocBlock::Image { alt, url, .. } => Some((alt.as_str(), url.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        imgs,
        vec![
            ("Sample Image", "assets/demo.png"),
            ("Quote Image", "assets/quote.jpg"),
            ("Table Image", "assets/table.webp"),
        ]
    );
}
