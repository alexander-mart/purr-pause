//! Procedural poster-a side-view cat, 32-bit 0xAARRGGBB.

const GROUND: u32 = 0xFF_1E_1E_28;
const PANEL: u32 = 0xFF_F6_F1_E4;
const CAT: u32 = 0xFF_00_00_00;
const EYE: u32 = 0xFF_F5_C5_18;

pub struct CatRenderer {
    width: u32,
    height: u32,
}

impl CatRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    #[must_use]
    pub fn render(&self, frame: u64) -> Vec<u32> {
        let w = self.width;
        let h = self.height;
        let mut buf = vec![GROUND; (w * h) as usize];

        let scale = w.min(h) as f64 / 240.0;
        let t = frame as f64 * 0.09;
        let bob = t.sin() * 4.0 * scale;
        let leg = t.sin() * 6.0 * scale;

        let cx = w as f64 / 2.0;
        let cy = h as f64 * 0.54 + bob;

        let panel_w = 168.0 * scale;
        let panel_h = 72.0 * scale;
        fill_rounded_rect(
            &mut buf,
            w,
            h,
            cx - panel_w / 2.0,
            cy - panel_h / 2.0,
            panel_w,
            panel_h,
            14.0 * scale,
            PANEL,
        );

        let body_y = cy + 8.0 * scale;
        fill_ellipse(
            &mut buf,
            w,
            h,
            cx - 8.0 * scale,
            body_y,
            52.0 * scale,
            22.0 * scale,
            CAT,
        );

        let head_x = cx + 48.0 * scale;
        let head_y = body_y - 14.0 * scale;
        fill_circle(&mut buf, w, h, head_x, head_y, 20.0 * scale, CAT);
        fill_triangle(
            &mut buf,
            w,
            h,
            head_x - 6.0 * scale,
            head_y - 22.0 * scale,
            10.0 * scale,
            CAT,
        );
        fill_triangle(
            &mut buf,
            w,
            h,
            head_x + 10.0 * scale,
            head_y - 24.0 * scale,
            11.0 * scale,
            CAT,
        );

        fill_ellipse(
            &mut buf,
            w,
            h,
            head_x + 6.0 * scale,
            head_y - 2.0 * scale,
            5.0 * scale,
            3.0 * scale,
            EYE,
        );
        fill_ellipse(
            &mut buf,
            w,
            h,
            head_x + 6.0 * scale,
            head_y + 4.0 * scale,
            4.0 * scale,
            2.5 * scale,
            EYE,
        );

        let tail_base_x = cx - 52.0 * scale;
        for i in 0..12 {
            let ang = std::f64::consts::PI * (0.55 + i as f64 * 0.045);
            let r = 10.0 * scale + i as f64 * 2.2 * scale;
            let tx = tail_base_x - ang.cos() * r;
            let ty = body_y - 18.0 * scale - ang.sin() * r * 0.85;
            fill_circle(&mut buf, w, h, tx, ty, (7.0 - i as f64 * 0.25).max(4.0) * scale, CAT);
        }

        let foot_y = body_y + 18.0 * scale;
        let paws = [
            (cx + 28.0 * scale, foot_y - leg * 0.35, 7.0 * scale, 14.0 * scale),
            (cx + 12.0 * scale, foot_y + leg * 0.2, 6.0 * scale, 16.0 * scale),
            (cx - 22.0 * scale, foot_y - leg * 0.15, 7.0 * scale, 15.0 * scale),
            (cx - 38.0 * scale, foot_y + leg * 0.4, 6.0 * scale, 13.0 * scale),
        ];
        for (px, py, rx, ry) in paws {
            fill_ellipse(&mut buf, w, h, px, py, rx, ry, CAT);
        }

        buf
    }
}

fn fill_circle(buf: &mut [u32], w: u32, h: u32, cx: f64, cy: f64, r: f64, color: u32) {
    let r2 = r * r;
    let y0 = (cy - r).floor().max(0.0) as u32;
    let y1 = (cy + r).ceil().min(h as f64 - 1.0) as u32;
    let x0 = (cx - r).floor().max(0.0) as u32;
    let x1 = (cx + r).ceil().min(w as f64 - 1.0) as u32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            if dx * dx + dy * dy <= r2 {
                buf[(y * w + x) as usize] = color;
            }
        }
    }
}

fn fill_ellipse(
    buf: &mut [u32],
    w: u32,
    h: u32,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    color: u32,
) {
    let y0 = (cy - ry).floor().max(0.0) as u32;
    let y1 = (cy + ry).ceil().min(h as f64 - 1.0) as u32;
    let x0 = (cx - rx).floor().max(0.0) as u32;
    let x1 = (cx + rx).ceil().min(w as f64 - 1.0) as u32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = (x as f64 + 0.5 - cx) / rx;
            let dy = (y as f64 + 0.5 - cy) / ry;
            if dx * dx + dy * dy <= 1.0 {
                buf[(y * w + x) as usize] = color;
            }
        }
    }
}

fn fill_triangle(buf: &mut [u32], w: u32, h: u32, cx: f64, top_y: f64, size: f64, color: u32) {
    let half = size / 2.0;
    let y0 = top_y.floor().max(0.0) as u32;
    let y1 = (top_y + size).ceil().min(h as f64 - 1.0) as u32;
    for y in y0..=y1 {
        let t = (y as f64 + 0.5 - top_y) / size;
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let half_w = half * (1.0 - t);
        let lx = (cx - half_w).floor().max(0.0) as u32;
        let rx = (cx + half_w).ceil().min(w as f64 - 1.0) as u32;
        for x in lx..=rx {
            buf[(y * w + x) as usize] = color;
        }
    }
}

fn fill_rounded_rect(
    buf: &mut [u32],
    w: u32,
    h: u32,
    x: f64,
    y: f64,
    rect_w: f64,
    rect_h: f64,
    radius: f64,
    color: u32,
) {
    let r = radius.min(rect_w / 2.0).min(rect_h / 2.0);
    fill_rect(buf, w, h, x + r, y, rect_w - 2.0 * r, rect_h, color);
    fill_rect(buf, w, h, x, y + r, rect_w, rect_h - 2.0 * r, color);
    fill_circle(buf, w, h, x + r, y + r, r, color);
    fill_circle(buf, w, h, x + rect_w - r, y + r, r, color);
    fill_circle(buf, w, h, x + r, y + rect_h - r, r, color);
    fill_circle(buf, w, h, x + rect_w - r, y + rect_h - r, r, color);
}

fn fill_rect(buf: &mut [u32], w: u32, h: u32, x: f64, y: f64, rw: f64, rh: f64, color: u32) {
    let x0 = x.floor().max(0.0) as u32;
    let y0 = y.floor().max(0.0) as u32;
    let x1 = (x + rw).ceil().min(w as f64) as u32;
    let y1 = (y + rh).ceil().min(h as f64) as u32;
    for row in y0..y1 {
        for col in x0..x1 {
            buf[(row * w + col) as usize] = color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_differ_from_animation() {
        let r = CatRenderer::new(120, 120);
        let a = r.render(0);
        let b = r.render(10);
        assert_ne!(a, b);
    }

    #[test]
    fn render_fills_buffer() {
        let r = CatRenderer::new(80, 80);
        let buf = r.render(5);
        assert_eq!(buf.len(), 80 * 80);
        assert!(buf.iter().any(|&p| p != GROUND));
    }
}
