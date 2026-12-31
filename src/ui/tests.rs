use super::*;

#[test]
fn truncate_to_width_preserves_short_and_adds_ellipsis() {
    assert_eq!(truncate_to_width("hello", 10), "hello");
    assert_eq!(truncate_to_width("hello world", 6), "hello…");
    assert_eq!(truncate_to_width("abc", 1), "…");
    assert_eq!(truncate_to_width("abc", 0), "");
}

#[test]
fn centered_reading_area_applies_padding_and_max_width() {
    let wide = Rect::new(0, 0, 140, 40);
    let centered = centered_reading_area(wide, 2, 96);
    assert_eq!(centered.width, 96);
    assert_eq!(centered.x, 22);

    let uncap = centered_reading_area(wide, 2, 0);
    assert_eq!(uncap.width, 136);
    assert_eq!(uncap.x, 2);
}

fn test_app() -> App {
    let mut cfg = crate::config::Config {
        use_terminal_theme: false,
        ..crate::config::Config::default()
    };
    cfg.kitty.images = crate::config::ProtocolMode::Off;
    cfg.kitty.text_sizing = crate::config::ProtocolMode::Off;
    App::new_from_text(
        "test.md",
        "# Title\n\nHello **world**\n\n- [ ] Task\n".to_string(),
        cfg,
    )
}

fn buffer_text(backend: &ratatui::backend::TestBackend) -> String {
    let buf = backend.buffer();
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn render_standard_and_narrow_layouts_without_panic() {
    let mut app = test_app();
    app.sidebar_open = true;
    app.outline_open = true;

    let mut wide =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).expect("wide terminal");
    wide.draw(|f| {
        let _ = render(f, &mut app);
    })
    .expect("render wide");
    assert!(buffer_text(wide.backend()).contains("Title"));

    let mut narrow = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 12))
        .expect("narrow terminal");
    narrow
        .draw(|f| {
            let _ = render(f, &mut app);
        })
        .expect("render narrow");
}

#[test]
fn render_all_overlays_without_panic() {
    let mut app = test_app();
    let overlays = [
        Overlay::Help,
        Overlay::ThemePicker {
            themes: Theme::all_names().to_vec(),
            selected: 0,
        },
        Overlay::InFileSearch {
            query: "world".to_string(),
            prev_query: None,
            prev_scroll: 0,
        },
        Overlay::Tasks {
            filter: crate::app::TaskFilter::All,
            items: Vec::new(),
            selected: 0,
        },
        Overlay::Harper { selected: 0 },
    ];
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).expect("test terminal");
    for overlay in overlays {
        app.overlay = overlay;
        term.draw(|f| {
            let _ = render(f, &mut app);
        })
        .expect("render overlay");
    }
}
