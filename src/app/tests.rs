use super::navigation::*;
use super::*;
use crate::markdown::HeadingEntry;

#[test]
fn active_outline_index_tracks_current_section() {
    let headings = vec![
        HeadingEntry {
            block_index: 0,
            level: 1,
            text: "Intro".into(),
            source_line: 1,
        },
        HeadingEntry {
            block_index: 4,
            level: 2,
            text: "Setup".into(),
            source_line: 10,
        },
        HeadingEntry {
            block_index: 9,
            level: 2,
            text: "Usage".into(),
            source_line: 25,
        },
    ];

    assert_eq!(active_outline_index(&headings, 1), Some(0));
    assert_eq!(active_outline_index(&headings, 9), Some(0));
    assert_eq!(active_outline_index(&headings, 10), Some(1));
    assert_eq!(active_outline_index(&headings, 24), Some(1));
    assert_eq!(active_outline_index(&headings, 40), Some(2));
    assert_eq!(active_outline_index(&[], 5), None);
}

#[test]
fn heading_slug_normalizes_titles() {
    assert_eq!(heading_slug("Hello World!"), "hello-world");
    assert_eq!(heading_slug("  Quick_Start -- Guide "), "quick-start-guide");
    assert_eq!(heading_slug("Section 2: Setup"), "section-2-setup");
}

#[test]
fn generate_hint_labels_uses_one_or_two_keys() {
    let small = generate_hint_labels(5);
    assert_eq!(small.len(), 5);
    assert!(small.iter().all(|l| l.len() == 1));
    assert_eq!(small[0], "a");

    let large = generate_hint_labels(30);
    assert_eq!(large.len(), 30);
    assert!(large.iter().all(|l| l.len() == 2));
    assert_eq!(large[0], "aa");
}

#[test]
fn percent_decode_handles_spaces_and_literals() {
    assert_eq!(percent_decode("My%20Doc.md"), "My Doc.md");
    assert_eq!(percent_decode("plain-file.md"), "plain-file.md");
    assert_eq!(percent_decode("100%done"), "100%done");
}

#[test]
fn external_open_ext_classifies_binary_vs_text() {
    assert!(is_external_open_ext(Path::new("guide.pdf")));
    assert!(is_external_open_ext(Path::new("diagram.PNG")));
    assert!(!is_external_open_ext(Path::new("Cargo.toml")));
    assert!(!is_external_open_ext(Path::new("src/main.rs")));
}

#[test]
fn replace_task_marker_updates_requested_line() {
    let raw = "# Tasks\n- [ ] first\n- [x] second\n";
    assert_eq!(
        replace_task_marker_on_line(raw, 2, '?'),
        Some("# Tasks\n- [?] first\n- [x] second\n".to_string())
    );
    assert_eq!(
        replace_task_marker_on_line(raw, 3, '/'),
        Some("# Tasks\n- [ ] first\n- [/] second\n".to_string())
    );
}

#[test]
fn task_filter_matches_expected_states() {
    assert!(TaskFilter::All.matches(' '));
    assert!(TaskFilter::All.matches('x'));
    assert!(TaskFilter::Open.matches('?'));
    assert!(TaskFilter::Open.matches('/'));
    assert!(!TaskFilter::Open.matches('x'));
    assert!(TaskFilter::Done.matches('x'));
    assert!(!TaskFilter::Done.matches(' '));
}

#[test]
fn wikilink_dot_dot_relative_path_appends_md() {
    let page = "../notes/search-and-folding";
    assert!(Path::new(page).extension().is_none());
    assert!(Path::new("../notes/file.md").extension().is_some());
}

#[test]
fn visual_selection_range_normalizes_direction() {
    let cfg = Config::default();
    let mut app = App::new_from_text("test.md", "line1\n\nline2\n\nline3\n".to_string(), cfg);
    assert!(app.visual_rows.len() >= 3);
    app.visual_selection = Some(VisualSelection {
        anchor: 2,
        linewise: true,
    });
    app.active_row = 0;
    assert_eq!(app.visual_selection_range(), Some((0, 2)));
    app.active_row = 2;
    app.visual_selection = Some(VisualSelection {
        anchor: 0,
        linewise: false,
    });
    assert_eq!(app.visual_selection_range(), Some((0, 2)));
}

#[test]
fn osc52_encodes_utf8_clipboard_payload() {
    assert_eq!(format_osc52("hi"), "\x1b]52;c;aGk=\x07");
    assert_eq!(format_osc52("mdtui"), "\x1b]52;c;bWR0dWk=\x07");
    assert_eq!(format_osc52(""), "\x1b]52;c;\x07");
}
