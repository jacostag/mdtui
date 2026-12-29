use std::collections::HashMap;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::theme::Theme;

/// Render a subset of Mermaid diagrams (`flowchart`/`graph` and `sequenceDiagram`)
/// as Unicode box-drawing lines styled with `theme`. Returns `None` for unsupported
/// diagram types or unparseable input so callers can fall back to raw code.
pub fn render_mermaid(code: &str, theme: &Theme) -> Option<Vec<Line<'static>>> {
    let first = code
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))?;
    let lower = first.to_ascii_lowercase();
    if lower.starts_with("flowchart") || lower.starts_with("graph") {
        let dir = first
            .split_whitespace()
            .nth(1)
            .unwrap_or("TD")
            .to_ascii_uppercase();
        render_flowchart(code, &dir, theme)
    } else if lower.starts_with("sequencediagram") {
        render_sequence(code, theme)
    } else {
        None
    }
}

fn strip_node_token(raw: &str) -> (String, Option<String>) {
    let s = raw.trim();
    for (open, close) in [
        ("((", "))"),
        ("[[", "]]"),
        ("[", "]"),
        ("(", ")"),
        ("{", "}"),
    ] {
        if let Some(pos) = s.find(open) {
            if let Some(end) = s.rfind(close) {
                if end > pos + open.len() - 1 {
                    let id = s[..pos].trim().to_string();
                    let label = s[pos + open.len()..end]
                        .trim()
                        .trim_matches('"')
                        .to_string();
                    let key = if id.is_empty() { label.clone() } else { id };
                    return (key, Some(label));
                }
            }
        }
    }
    let id = s.trim_matches('"').to_string();
    (id, None)
}

fn split_edge(line: &str) -> Option<(&str, &str, Option<String>)> {
    // Supported arrows: -->|label|, -.->|label|, ==>|label|, -->, -.->, ==>, ->, ---
    let arrows = ["-->", "-.->", "==>", "->", "---"];
    for arrow in arrows {
        if let Some(pos) = line.find(arrow) {
            let lhs = line[..pos].trim();
            let mut rhs = line[pos + arrow.len()..].trim();
            let mut label = None;
            if let Some(after_pipe) = rhs.strip_prefix('|') {
                if let Some(end_pipe) = after_pipe.find('|') {
                    label = Some(after_pipe[..end_pipe].trim().to_string());
                    rhs = after_pipe[end_pipe + 1..].trim();
                }
            }
            if !lhs.is_empty() && !rhs.is_empty() {
                return Some((lhs, rhs, label));
            }
        }
    }
    // Support `-- label -->` syntax
    if let Some(start) = line.find("--") {
        let rest = &line[start + 2..];
        if let Some(end) = rest.find("-->") {
            let lhs = line[..start].trim();
            let label = rest[..end].trim();
            let rhs = rest[end + 3..].trim();
            if !lhs.is_empty() && !rhs.is_empty() {
                return Some((lhs, rhs, (!label.is_empty()).then(|| label.to_string())));
            }
        }
    }
    None
}

fn render_flowchart(code: &str, dir: &str, theme: &Theme) -> Option<Vec<Line<'static>>> {
    let mut labels: HashMap<String, String> = HashMap::new();
    let mut edges: Vec<(String, String, Option<String>)> = Vec::new();
    let mut order: Vec<String> = Vec::new();

    let register = |id: &str,
                    lbl: Option<String>,
                    labels: &mut HashMap<String, String>,
                    order: &mut Vec<String>| {
        if !labels.contains_key(id) {
            order.push(id.to_string());
            labels.insert(id.to_string(), lbl.unwrap_or_else(|| id.to_string()));
        } else if let Some(l) = lbl {
            labels.insert(id.to_string(), l);
        }
    };

    for raw in code.lines().skip(1) {
        let line = raw.trim().trim_end_matches(';');
        if line.is_empty()
            || line.starts_with("%%")
            || line.starts_with("subgraph")
            || line == "end"
            || line.starts_with("classDef")
            || line.starts_with("class ")
            || line.starts_with("style ")
            || line.starts_with("linkStyle ")
        {
            continue;
        }
        if let Some((lhs, rhs, edge_lbl)) = split_edge(line) {
            let (from_id, from_lbl) = strip_node_token(lhs);
            let (to_id, to_lbl) = strip_node_token(rhs);
            register(&from_id, from_lbl, &mut labels, &mut order);
            register(&to_id, to_lbl, &mut labels, &mut order);
            edges.push((from_id, to_id, edge_lbl));
        } else {
            let (id, lbl) = strip_node_token(line);
            if !id.is_empty() {
                register(&id, lbl, &mut labels, &mut order);
            }
        }
    }

    if order.is_empty() {
        return None;
    }

    let border_style = Style::default().fg(theme.accent).bg(theme.code_bg);
    let text_style = Style::default()
        .fg(theme.fg)
        .bg(theme.code_bg)
        .add_modifier(Modifier::BOLD);
    let arrow_style = Style::default().fg(theme.muted).bg(theme.code_bg);
    let label_style = Style::default().fg(theme.warning).bg(theme.code_bg);
    let pad_style = Style::default().bg(theme.code_bg);

    let horizontal = matches!(dir, "LR" | "RL");
    let mut lines = Vec::new();

    if horizontal && !edges.is_empty() {
        // Render each edge cleanly left-to-right (reverse order for RL).
        let is_rl = dir == "RL";
        for (from, to, edge_lbl) in &edges {
            let (a_lbl, b_lbl) = if is_rl {
                (&labels[to], &labels[from])
            } else {
                (&labels[from], &labels[to])
            };
            let aw = a_lbl.chars().count() + 2;
            let bw = b_lbl.chars().count() + 2;
            let conn_text = edge_lbl.as_deref().unwrap_or("");
            let conn_w = conn_text.chars().count().max(3) + 2;
            let mid_top = if conn_text.is_empty() {
                " ".repeat(conn_w)
            } else {
                format!(" {conn_text} ")
            };
            let mid_line = if is_rl {
                format!("◀{}", "─".repeat(conn_w.saturating_sub(1)))
            } else {
                format!("{}▶", "─".repeat(conn_w.saturating_sub(1)))
            };
            lines.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled(format!("┌{}┐", "─".repeat(aw)), border_style),
                Span::styled(mid_top, label_style),
                Span::styled(format!("┌{}┐", "─".repeat(bw)), border_style),
            ]));
            lines.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled("│", border_style),
                Span::styled(format!(" {a_lbl} "), text_style),
                Span::styled("│", border_style),
                Span::styled(mid_line, arrow_style),
                Span::styled("│", border_style),
                Span::styled(format!(" {b_lbl} "), text_style),
                Span::styled("│", border_style),
            ]));
            lines.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled(format!("└{}┘", "─".repeat(aw)), border_style),
                Span::styled(" ".repeat(conn_w), pad_style),
                Span::styled(format!("└{}┘", "─".repeat(bw)), border_style),
            ]));
        }
    } else {
        // Vertical layout: stacked centered boxes connected by ↓/↑ arrows.
        let box_inner_w = labels
            .values()
            .map(|s| s.chars().count())
            .max()
            .unwrap_or(1)
            .max(4)
            + 2;
        let center_col = box_inner_w / 2 + 1;
        let is_bt = dir == "BT";

        let draw_box = |lbl: &str, out: &mut Vec<Line<'static>>| {
            let pad_total = box_inner_w.saturating_sub(lbl.chars().count());
            let left = pad_total / 2;
            let right = pad_total - left;
            out.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled(format!("┌{}┐", "─".repeat(box_inner_w)), border_style),
            ]));
            out.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled("│", border_style),
                Span::styled(
                    format!("{}{lbl}{}", " ".repeat(left), " ".repeat(right)),
                    text_style,
                ),
                Span::styled("│", border_style),
            ]));
            out.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled(format!("└{}┘", "─".repeat(box_inner_w)), border_style),
            ]));
        };

        let draw_arrow = |lbl: Option<&str>, out: &mut Vec<Line<'static>>| {
            let indent = " ".repeat(center_col);
            let mut spans = vec![
                Span::styled("│ ", arrow_style),
                Span::styled(format!("{indent}│"), arrow_style),
            ];
            if let Some(text) = lbl.filter(|s| !s.is_empty()) {
                spans.push(Span::styled(format!(" {text}"), label_style));
            }
            out.push(Line::from(spans));
            out.push(Line::from(vec![
                Span::styled("│ ", arrow_style),
                Span::styled(format!("{indent}{}", if is_bt { "▲" } else { "▼" }), arrow_style),
            ]));
        };

        // Check if edges form a simple chain matching `order`; otherwise render nodes + edge summary.
        let is_simple_chain = edges.len() + 1 == order.len()
            && edges
                .iter()
                .zip(order.windows(2))
                .all(|((f, t, _), w)| f == &w[0] && t == &w[1]);

        if is_simple_chain {
            for (idx, id) in order.iter().enumerate() {
                draw_box(&labels[id], &mut lines);
                if let Some((_, _, lbl)) = edges.get(idx) {
                    draw_arrow(lbl.as_deref(), &mut lines);
                }
            }
        } else {
            for id in &order {
                draw_box(&labels[id], &mut lines);
            }
            if !edges.is_empty() {
                lines.push(Line::from(vec![Span::styled("│ ", arrow_style)]));
                for (from, to, lbl) in &edges {
                    let mut spans = vec![
                        Span::styled("│ ", arrow_style),
                        Span::styled(labels[from].clone(), text_style),
                        Span::styled(if is_bt { " ◀── " } else { " ──▶ " }, arrow_style),
                        Span::styled(labels[to].clone(), text_style),
                    ];
                    if let Some(text) = lbl.as_deref().filter(|s| !s.is_empty()) {
                        spans.push(Span::styled(format!("  ({text})"), label_style));
                    }
                    lines.push(Line::from(spans));
                }
            }
        }
    }

    Some(lines)
}

fn split_seq_msg(line: &str) -> Option<(String, String, bool, String)> {
    let arrows = [("-->>", true), ("->>", false), ("-->", true), ("->", false)];
    let (lhs_rhs, msg) = line.split_once(':')?;
    for (arrow, dashed) in arrows {
        if let Some((from, to)) = lhs_rhs.split_once(arrow) {
            let f = from.trim();
            let t = to.trim();
            if !f.is_empty() && !t.is_empty() {
                return Some((f.to_string(), t.to_string(), dashed, msg.trim().to_string()));
            }
        }
    }
    None
}

fn render_sequence(code: &str, theme: &Theme) -> Option<Vec<Line<'static>>> {
    let mut participants: Vec<String> = Vec::new();
    let mut aliases: HashMap<String, String> = HashMap::new();
    let mut messages: Vec<(String, String, bool, String)> = Vec::new();

    let add_participant = |id: &str,
                           alias: Option<String>,
                           participants: &mut Vec<String>,
                           aliases: &mut HashMap<String, String>| {
        if !aliases.contains_key(id) {
            participants.push(id.to_string());
            aliases.insert(id.to_string(), alias.unwrap_or_else(|| id.to_string()));
        } else if let Some(a) = alias {
            aliases.insert(id.to_string(), a);
        }
    };

    for raw in code.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            if let Some((id, alias)) = rest.split_once(" as ") {
                add_participant(
                    id.trim(),
                    Some(alias.trim().to_string()),
                    &mut participants,
                    &mut aliases,
                );
            } else {
                add_participant(rest.trim(), None, &mut participants, &mut aliases);
            }
        } else if let Some((from, to, dashed, msg)) = split_seq_msg(line) {
            add_participant(&from, None, &mut participants, &mut aliases);
            add_participant(&to, None, &mut participants, &mut aliases);
            messages.push((from, to, dashed, msg));
        }
    }

    if participants.is_empty() || messages.is_empty() {
        return None;
    }

    let col_w = participants
        .iter()
        .map(|p| aliases[p].chars().count() + 4)
        .max()
        .unwrap_or(10)
        .max(10);
    let idx_of: HashMap<&str, usize> = participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_str(), i))
        .collect();
    let total_w = participants.len() * col_w;
    let center = |i: usize| i * col_w + col_w / 2;

    let border_style = Style::default().fg(theme.accent).bg(theme.code_bg);
    let text_style = Style::default()
        .fg(theme.fg)
        .bg(theme.code_bg)
        .add_modifier(Modifier::BOLD);
    let pipe_style = Style::default().fg(theme.muted).bg(theme.code_bg);
    let msg_style = Style::default().fg(theme.warning).bg(theme.code_bg);

    let mut lines = Vec::new();
    let mut top = String::new();
    let mut mid = String::new();
    let mut bot = String::new();
    for p in &participants {
        let lbl = &aliases[p];
        let inner = col_w - 2;
        let pad = inner.saturating_sub(lbl.chars().count());
        let l = pad / 2;
        let r = pad - l;
        top.push_str(&format!("┌{}┐", "─".repeat(inner)));
        mid.push_str(&format!("│{}{lbl}{}│", " ".repeat(l), " ".repeat(r)));
        bot.push_str(&format!("└{}┘", "─".repeat(inner)));
    }
    lines.push(Line::from(vec![
        Span::styled("│ ", pipe_style),
        Span::styled(top, border_style),
    ]));
    lines.push(Line::from(vec![
        Span::styled("│ ", pipe_style),
        Span::styled(mid, text_style),
    ]));
    lines.push(Line::from(vec![
        Span::styled("│ ", pipe_style),
        Span::styled(bot, border_style),
    ]));

    let empty_lifelines = |buf: &mut [char]| {
        for i in 0..participants.len() {
            buf[center(i)] = '│';
        }
    };

    for (from, to, dashed, msg) in &messages {
        let fi = idx_of[from.as_str()];
        let ti = idx_of[to.as_str()];
        let (lo, hi) = (center(fi).min(center(ti)), center(fi).max(center(ti)));

        // Message text row
        let mut text_row = vec![' '; total_w];
        empty_lifelines(&mut text_row);
        if fi != ti && !msg.is_empty() {
            let span_w = hi - lo - 1;
            let trimmed: String = msg.chars().take(span_w).collect();
            let start = lo + 1 + span_w.saturating_sub(trimmed.chars().count()) / 2;
            for (k, ch) in trimmed.chars().enumerate() {
                if start + k < total_w {
                    text_row[start + k] = ch;
                }
            }
        }
        lines.push(Line::from(vec![
            Span::styled("│ ", pipe_style),
            Span::styled(text_row.into_iter().collect::<String>(), msg_style),
        ]));

        // Arrow row
        let mut arrow_row = vec![' '; total_w];
        empty_lifelines(&mut arrow_row);
        if fi != ti {
            let ch = if *dashed { '┄' } else { '─' };
            for slot in &mut arrow_row[lo + 1..hi] {
                *slot = ch;
            }
            if fi < ti {
                arrow_row[hi - 1] = '▶';
            } else {
                arrow_row[lo + 1] = '◀';
            }
        }
        lines.push(Line::from(vec![
            Span::styled("│ ", pipe_style),
            Span::styled(arrow_row.into_iter().collect::<String>(), pipe_style),
        ]));
    }

    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_flowchart_chain() {
        let theme = Theme::catppuccin_mocha();
        let src = "flowchart TD\nA[Start] --> B[End]";
        let lines = render_mermaid(src, &theme).expect("should render");
        let joined: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.as_ref()))
            .collect();
        assert!(joined.contains("Start"));
        assert!(joined.contains("End"));
        assert!(joined.contains('▼'));
    }

    #[test]
    fn renders_sequence_diagram() {
        let theme = Theme::catppuccin_mocha();
        let src = "sequenceDiagram\nAlice->>Bob: Hi\nBob-->>Alice: Hello";
        let lines = render_mermaid(src, &theme).expect("should render");
        let joined: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.as_ref()))
            .collect();
        assert!(joined.contains("Alice"));
        assert!(joined.contains("Bob"));
        assert!(joined.contains("Hi"));
        assert!(joined.contains('▶'));
        assert!(joined.contains('◀'));
    }

    #[test]
    fn unsupported_diagram_returns_none() {
        let theme = Theme::catppuccin_mocha();
        assert!(render_mermaid("pie\n\"A\": 50\n\"B\": 50", &theme).is_none());
    }
}
