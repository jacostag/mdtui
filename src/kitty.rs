use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};

use image::AnimationDecoder;
use image::codecs::gif::GifDecoder;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::config::{HeadingScale, ProtocolMode};

/// Detected terminal protocol capabilities.
#[derive(Debug, Clone, Copy)]
pub struct KittyCapabilities {
    pub text_sizing: bool,
    pub images: bool,
    pub animation: bool,
}

impl KittyCapabilities {
    pub fn detect(text_sizing_mode: ProtocolMode, images_mode: ProtocolMode) -> Self {
        let is_kitty = std::env::var("KITTY_WINDOW_ID").is_ok()
            || std::env::var("TERM")
                .map(|t| t.contains("kitty"))
                .unwrap_or(false);
        let is_ghostty = std::env::var("TERM_PROGRAM")
            .map(|t| t.eq_ignore_ascii_case("ghostty"))
            .unwrap_or(false)
            || std::env::var("GHOSTTY_RESOURCES_DIR").is_ok();
        let is_wezterm = std::env::var("TERM_PROGRAM")
            .map(|t| t.eq_ignore_ascii_case("WezTerm"))
            .unwrap_or(false);

        let text_sizing = match text_sizing_mode {
            ProtocolMode::On => true,
            ProtocolMode::Off => false,
            ProtocolMode::Auto => is_kitty,
        };

        let images = match images_mode {
            ProtocolMode::On => true,
            ProtocolMode::Off => false,
            ProtocolMode::Auto => is_kitty || is_ghostty || is_wezterm,
        };

        let animation = images && (is_kitty || is_ghostty);

        Self {
            text_sizing,
            images,
            animation,
        }
    }
}

/// A deferred Kitty OSC 66 text-sizing draw emitted after Ratatui flushes its buffer.
#[derive(Debug, Clone)]
pub struct Osc66Overlay {
    /// 0-indexed screen column.
    pub col: u16,
    /// 0-indexed screen row.
    pub row: u16,
    /// Maximum terminal cell width available for this heading.
    pub max_cols: u16,
    pub text: String,
    pub scale: HeadingScale,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

/// Flush all queued Kitty OSC 66 overlays directly to stdout after `terminal.draw()`.
pub fn flush_osc66_overlays(overlays: &[Osc66Overlay]) -> io::Result<()> {
    if overlays.is_empty() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    // Save cursor position once
    write!(out, "\x1b7")?;
    for item in overlays {
        let sanitized = sanitize_osc_payload(&item.text, item.max_cols, item.scale.scale);
        if sanitized.is_empty() {
            continue;
        }
        // Move cursor (1-indexed ANSI CUP)
        write!(out, "\x1b[{};{}H", item.row + 1, item.col + 1)?;
        // Apply color & bold SGR
        if item.bold {
            write!(out, "\x1b[1m")?;
        }
        write_sgr_fg(&mut out, item.fg)?;
        write_sgr_bg(&mut out, item.bg)?;
        // Emit OSC 66 sequence: ESC ] 66 ; metadata ; text ST
        let meta = format_osc66_meta(item.scale);
        write!(out, "\x1b]66;{meta};{sanitized}\x1b\\")?;
        write!(out, "\x1b[0m")?;
    }
    // Restore cursor position
    write!(out, "\x1b8")?;
    out.flush()
}

/// Delete all visible Kitty graphics placements so stale images never linger after file or modal changes.
pub fn clear_graphics(images_enabled: bool) -> io::Result<()> {
    if !images_enabled {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    write!(out, "\x1b_Ga=d,d=A\x1b\\")?;
    out.flush()
}

fn format_osc66_meta(scale: HeadingScale) -> String {
    let s = scale.scale.clamp(1, 7);
    if scale.num > 0 && scale.den > 0 && scale.num <= 15 && scale.den <= 15 {
        format!("s={s}:n={}:d={}", scale.num, scale.den)
    } else {
        format!("s={s}")
    }
}

/// Strip control characters and clip text so it fits within `max_cols` cells at scale `s`
/// and stays within OSC 66's 4096-byte payload cap.
fn sanitize_osc_payload(raw: &str, max_cols: u16, scale: u8) -> String {
    let s = scale.max(1) as usize;
    let max_chars = (max_cols as usize / s).max(1);
    let mut out = String::new();
    let mut chars = 0usize;
    for ch in raw.chars() {
        if ch.is_control() {
            continue;
        }
        if chars >= max_chars {
            if max_chars > 1 {
                out.pop();
                out.push('…');
            }
            break;
        }
        if out.len() + ch.len_utf8() > 4000 {
            break;
        }
        out.push(ch);
        chars += 1;
    }
    out
}

fn write_sgr_fg(out: &mut impl Write, color: Color) -> io::Result<()> {
    match color {
        Color::Rgb(r, g, b) => write!(out, "\x1b[38;2;{r};{g};{b}m"),
        Color::Indexed(i) => write!(out, "\x1b[38;5;{i}m"),
        _ => Ok(()),
    }
}

fn write_sgr_bg(out: &mut impl Write, color: Color) -> io::Result<()> {
    match color {
        Color::Rgb(r, g, b) => write!(out, "\x1b[48;2;{r};{g};{b}m"),
        Color::Indexed(i) => write!(out, "\x1b[48;5;{i}m"),
        _ => Ok(()),
    }
}

const MAX_GIF_FRAMES: usize = 64;
const MAX_GIF_BYTES: usize = 16 * 1024 * 1024;
const MIN_GIF_DELAY_MS: u32 = 20;

/// Decoded animated GIF frames (RGBA8 + delay in ms), capped for memory safety.
#[derive(Debug, Clone)]
pub struct GifAnimation {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub frames: Vec<(Vec<u8>, u32)>,
}

/// Deferred Kitty animation draw emitted after `terminal.draw()`.
#[derive(Debug, Clone)]
pub struct GifOverlay {
    pub rect: Rect,
    pub path: PathBuf,
}

/// Decode a multi-frame GIF if within frame/memory caps; returns `None` for single-frame
/// GIFs or oversized animations so callers fall back to static first-frame rendering.
pub fn load_gif_animation(path: &Path, id: u32) -> Option<GifAnimation> {
    let file = File::open(path).ok()?;
    let decoder = GifDecoder::new(BufReader::new(file)).ok()?;
    let mut frames = Vec::new();
    let mut width = 0u32;
    let mut height = 0u32;
    let mut total_bytes = 0usize;

    for frame_res in decoder.into_frames() {
        if frames.len() >= MAX_GIF_FRAMES {
            return None;
        }
        let frame = frame_res.ok()?;
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay_ms = numer
            .checked_div(denom)
            .map_or(100, |d| d.max(MIN_GIF_DELAY_MS));
        let buf = frame.into_buffer();
        if width == 0 {
            width = buf.width();
            height = buf.height();
        }
        let raw = buf.into_raw();
        total_bytes = total_bytes.saturating_add(raw.len());
        if total_bytes > MAX_GIF_BYTES {
            return None;
        }
        frames.push((raw, delay_ms));
    }

    if frames.len() <= 1 || width == 0 || height == 0 {
        return None;
    }

    Some(GifAnimation {
        id,
        width,
        height,
        frames,
    })
}

/// Transmit and start playing a Kitty graphics animation inside `rect`.
pub fn draw_kitty_animation(rect: Rect, anim: &GifAnimation) -> io::Result<()> {
    if rect.width == 0 || rect.height == 0 || anim.frames.is_empty() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    write!(out, "\x1b7\x1b[{};{}H", rect.y + 1, rect.x + 1)?;

    for (idx, (rgba, delay_ms)) in anim.frames.iter().enumerate() {
        let encoded = encode_base64(rgba);
        let chunks: Vec<&[u8]> = encoded.as_bytes().chunks(4096).collect();
        for (cidx, chunk) in chunks.iter().enumerate() {
            let more = u8::from(cidx + 1 < chunks.len());
            if cidx == 0 {
                if idx == 0 {
                    write!(
                        out,
                        "\x1b_Ga=T,f=32,s={},v={},i={},q=2,c={},r={},z={},m={more};",
                        anim.width, anim.height, anim.id, rect.width, rect.height, delay_ms
                    )?;
                } else {
                    write!(
                        out,
                        "\x1b_Ga=f,f=32,s={},v={},i={},q=2,z={},m={more};",
                        anim.width, anim.height, anim.id, delay_ms
                    )?;
                }
            } else {
                write!(out, "\x1b_Gm={more};")?;
            }
            out.write_all(chunk)?;
            write!(out, "\x1b\\")?;
        }
    }

    // Start looping animation immediately.
    write!(out, "\x1b_Ga=a,i={},s=3,v=1,q=2\x1b\\\x1b8", anim.id)?;
    out.flush()
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 {
            chunk[1] as usize
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            chunk[2] as usize
        } else {
            0
        };
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((b1 & 0x0f) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[b2 & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_encodes_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn format_osc66_meta_handles_integer_fractional_and_clamping() {
        assert_eq!(
            format_osc66_meta(HeadingScale {
                scale: 2,
                num: 0,
                den: 0
            }),
            "s=2"
        );
        assert_eq!(
            format_osc66_meta(HeadingScale {
                scale: 2,
                num: 3,
                den: 4
            }),
            "s=2:n=3:d=4"
        );
        assert_eq!(
            format_osc66_meta(HeadingScale {
                scale: 0,
                num: 0,
                den: 0
            }),
            "s=1"
        );
        assert_eq!(
            format_osc66_meta(HeadingScale {
                scale: 9,
                num: 0,
                den: 0
            }),
            "s=7"
        );
    }

    #[test]
    fn sanitize_osc_payload_strips_controls_and_truncates() {
        assert_eq!(sanitize_osc_payload("hi\x1b\n\t!", 20, 1), "hi!");
        assert_eq!(sanitize_osc_payload("abcdefghij", 10, 2), "abcd…");
        let huge = "a".repeat(5000);
        let clipped = sanitize_osc_payload(&huge, 6000, 1);
        assert!(clipped.len() <= 4000);
    }

    #[test]
    fn detect_respects_explicit_on_and_off_modes() {
        let on = KittyCapabilities::detect(ProtocolMode::On, ProtocolMode::On);
        assert!(on.text_sizing);
        assert!(on.images);

        let off = KittyCapabilities::detect(ProtocolMode::Off, ProtocolMode::Off);
        assert!(!off.text_sizing);
        assert!(!off.images);
        assert!(!off.animation);
    }

    #[test]
    fn load_gif_animation_returns_none_for_missing_or_invalid_file() {
        assert!(load_gif_animation(Path::new("/nonexistent/mdtui.gif"), 1).is_none());

        let path = std::env::temp_dir().join(format!("mdtui-bad-{}.gif", std::process::id()));
        std::fs::write(&path, b"not a gif").expect("write bad gif");
        assert!(load_gif_animation(&path, 1).is_none());
        let _ = std::fs::remove_file(&path);
    }
}
