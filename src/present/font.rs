//! Tiny 5×7 bitmap glyphs for break captions (digits + needed Cyrillic).

const GLYPH_W: u32 = 5;
const SCALE: u32 = 2;
pub(crate) const TEXT_COLOR: u32 = 0xFF_D8_D8_E8;

/// One row: five LSBs are ink pixels.
type Glyphs = [u8; 7];

fn glyph(ch: char) -> Option<Glyphs> {
    Some(match ch {
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        ':' => [0x00, 0x00, 0x0A, 0x00, 0x0A, 0x00, 0x00],
        '—' | '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        'А' | 'а' => [0x04, 0x0A, 0x11, 0x11, 0x1F, 0x11, 0x11],
        'Б' | 'б' => [0x1E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        'В' | 'в' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'Г' | 'г' => [0x1F, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10],
        'Д' | 'д' => [0x06, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x1F],
        'Е' | 'е' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'И' | 'и' => [0x11, 0x11, 0x13, 0x15, 0x19, 0x11, 0x11],
        'Й' | 'й' => [0x0A, 0x05, 0x12, 0x16, 0x1A, 0x12, 0x12],
        'К' | 'к' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'Л' | 'л' => [0x07, 0x09, 0x09, 0x09, 0x09, 0x09, 0x11],
        'М' | 'м' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'Н' | 'н' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'О' | 'о' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'П' | 'п' => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11],
        'Р' | 'р' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'С' | 'с' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'Т' | 'т' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'У' | 'у' => [0x11, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'Ф' | 'ф' => [0x04, 0x0A, 0x11, 0x1F, 0x11, 0x0A, 0x04],
        'Х' | 'х' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Ц' | 'ц' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x13, 0x1D],
        'Ч' | 'ч' => [0x11, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x01],
        'Ш' | 'ш' => [0x15, 0x15, 0x15, 0x15, 0x15, 0x15, 0x1F],
        'Ъ' | 'ъ' => [0x10, 0x10, 0x16, 0x19, 0x11, 0x11, 0x0E],
        'Ы' | 'ы' => [0x11, 0x11, 0x11, 0x19, 0x15, 0x15, 0x19],
        'Ь' | 'ь' => [0x10, 0x10, 0x12, 0x12, 0x12, 0x12, 0x1C],
        'Э' | 'э' => [0x0E, 0x11, 0x01, 0x0F, 0x01, 0x11, 0x0E],
        'Ю' | 'ю' => [0x13, 0x15, 0x19, 0x1D, 0x19, 0x15, 0x13],
        'Я' | 'я' => [0x0F, 0x11, 0x11, 0x0F, 0x05, 0x09, 0x11],
        'Ё' | 'ё' => [0x0A, 0x05, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'Ж' | 'ж' => [0x1B, 0x0A, 0x04, 0x0A, 0x1B, 0x0A, 0x04],
        'З' | 'з' => [0x0E, 0x11, 0x02, 0x04, 0x02, 0x11, 0x0E],
        _ => return None,
    })
}

fn blit_glyph(buf: &mut [u32], w: u32, h: u32, x0: u32, y0: u32, rows: &Glyphs, color: u32) {
    for (row_i, &row) in rows.iter().enumerate() {
        for col in 0..GLYPH_W {
            if row & (1 << (GLYPH_W - 1 - col)) != 0 {
                for sy in 0..SCALE {
                    for sx in 0..SCALE {
                        let x = x0 + col * SCALE + sx;
                        let y = y0 + row_i as u32 * SCALE + sy;
                        if x < w && y < h {
                            buf[(y * w + x) as usize] = color;
                        }
                    }
                }
            }
        }
    }
}

/// Baseline step when a line wraps. Matches the phase-1 caption gap.
const LINE_STEP: u32 = 20;

/// Draw UTF-8 text at `(x, y)`. Wrap on spaces so each drawn glyph fits.
/// Return the baseline where the next block can start.
pub fn draw_text(buf: &mut [u32], w: u32, h: u32, x: u32, y: u32, text: &str) -> u32 {
    draw_text_color(buf, w, h, x, y, text, TEXT_COLOR)
}

pub fn draw_text_color(
    buf: &mut [u32],
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    text: &str,
    color: u32,
) -> u32 {
    let (spots, next) = layout_spots(w, h, x, y, text);
    for spot in spots {
        if let Some(g) = glyph(spot.ch) {
            blit_glyph(buf, w, h, spot.x, spot.y, &g, color);
        }
    }
    next
}

/// Inclusive ink box of the glyphs, plus one pixel of padding on each side.
/// `None` when the text draws nothing.
pub fn text_ink_bounds(w: u32, h: u32, x: u32, y: u32, text: &str) -> Option<(u32, u32, u32, u32)> {
    let (spots, _) = layout_spots(w, h, x, y, text);
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let glyph_px = GLYPH_W * SCALE;
    let line_h = 7 * SCALE;
    let mut any = false;
    for spot in spots {
        if spot.ch == ' ' {
            continue;
        }
        any = true;
        min_x = min_x.min(spot.x);
        min_y = min_y.min(spot.y);
        max_x = max_x.max(spot.x.saturating_add(glyph_px));
        max_y = max_y.max(spot.y.saturating_add(line_h));
    }
    if !any {
        return None;
    }
    let x0 = min_x.saturating_sub(3);
    let y0 = min_y.saturating_sub(3);
    let x1 = max_x.saturating_add(3).min(w);
    let y1 = max_y.saturating_add(3).min(h);
    Some((x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)))
}

struct Spot {
    x: u32,
    y: u32,
    ch: char,
}

fn layout_spots(w: u32, h: u32, x: u32, y: u32, text: &str) -> (Vec<Spot>, u32) {
    let advance = GLYPH_W * SCALE + SCALE;
    let glyph_px = GLYPH_W * SCALE;
    let line_h = 7 * SCALE;
    if w == 0 || h == 0 || text.is_empty() {
        return (Vec::new(), y);
    }
    let mut spots = Vec::new();
    let mut cx = x;
    let mut cy = y;
    let mut used = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if cy.saturating_add(line_h) > h {
            break;
        }
        if chars[i] == ' ' {
            if cx == x {
                i += 1;
                continue;
            }
            if cx.saturating_add(glyph_px) > w {
                cx = x;
                cy = cy.saturating_add(LINE_STEP);
                i += 1;
                continue;
            }
            spots.push(Spot {
                x: cx,
                y: cy,
                ch: ' ',
            });
            cx = cx.saturating_add(advance);
            used = true;
            i += 1;
            continue;
        }
        let word_start = i;
        while i < chars.len() && chars[i] != ' ' {
            i += 1;
        }
        if cx != x && !word_fits(cx, i - word_start, w, glyph_px, advance) {
            cx = x;
            cy = cy.saturating_add(LINE_STEP);
        }
        let mut k = word_start;
        while k < i {
            if cy.saturating_add(line_h) > h {
                break;
            }
            if cx.saturating_add(glyph_px) > w {
                if cx == x {
                    break;
                }
                cx = x;
                cy = cy.saturating_add(LINE_STEP);
                continue;
            }
            spots.push(Spot {
                x: cx,
                y: cy,
                ch: chars[k],
            });
            cx = cx.saturating_add(advance);
            used = true;
            k += 1;
        }
    }
    if !used {
        return (spots, y);
    }
    (spots, cy.saturating_add(LINE_STEP))
}

fn word_fits(cx: u32, n: usize, w: u32, glyph_px: u32, advance: u32) -> bool {
    if n == 0 {
        return true;
    }
    let last = cx.saturating_add(advance.saturating_mul((n - 1) as u32));
    last.saturating_add(glyph_px) <= w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink_pixels(ch: char) -> usize {
        let Some(rows) = glyph(ch) else {
            return 0;
        };
        let mut n = 0usize;
        for row in rows {
            for col in 0..GLYPH_W {
                if row & (1 << (GLYPH_W - 1 - col)) != 0 {
                    n += (SCALE * SCALE) as usize;
                }
            }
        }
        n
    }

    #[test]
    fn digits_and_cyrillic_render_ink() {
        let mut buf = vec![0u32; 240 * 32];
        draw_text(&mut buf, 240, 32, 4, 4, "Работа 100с.");
        assert!(buf.iter().any(|&p| p == TEXT_COLOR));
    }

    #[test]
    fn long_line_wraps_without_clipping_glyphs() {
        let text = "Работа 1200с. Перерыв 3/20с";
        let w = 240u32;
        let h = 80u32;
        let mut buf = vec![0u32; (w * h) as usize];
        let next = draw_text(&mut buf, w, h, 6, 6, text);
        assert!(next > 6 + LINE_STEP);
        let ink = buf.iter().filter(|&&p| p == TEXT_COLOR).count();
        let expect: usize = text.chars().map(ink_pixels).sum();
        assert_eq!(ink, expect);
        assert!(expect > 0);
    }
}