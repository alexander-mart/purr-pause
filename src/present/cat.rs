//! Procedural cat sprite (breathe + sway), 32-bit 0xAARRGGBB.

const BODY: u32 = 0xFF_E8_A8_5C;
const BELLY: u32 = 0xFF_F5_D7_9E;
const STRIPE: u32 = 0xFF_C4_7A_3A;
const EYE: u32 = 0xFF_1A_1A_1A;
const NOSE: u32 = 0xFF_E8_8E_9E;
const WHISKER: u32 = 0xFF_DD_DD_DD;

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
        let mut buf = vec![0xFF_1E_1E_28u32; (w * h) as usize];

        let t = frame as f64 * 0.07;
        let breathe = 1.0 + 0.07 * t.sin();
        let sway = t.mul_add(0.04, 0.0).sin() * (w as f64 * 0.04);

        let cx = w as f64 / 2.0 + sway;
        let cy = h as f64 * 0.52;

        let scale = (w.min(h) as f64) / 240.0;

        fill_ellipse(
            &mut buf,
            w,
            h,
            cx,
            cy + 35.0 * scale * breathe,
            55.0 * scale,
            42.0 * scale * breathe,
            BODY,
        );
        fill_ellipse(
            &mut buf,
            w,
            h,
            cx,
            cy + 40.0 * scale * breathe,
            35.0 * scale,
            28.0 * scale,
            BELLY,
        );
        for dx in [-18.0, 18.0] {
            fill_ellipse(
                &mut buf,
                w,
                h,
                cx + dx * scale,
                cy + 55.0 * scale,
                14.0 * scale,
                10.0 * scale,
                BODY,
            );
        }

        fill_circle(
            &mut buf,
            w,
            h,
            cx,
            cy - 35.0 * scale * breathe,
            38.0 * scale * breathe,
            BODY,
        );
        for (ex, ey) in [(-14.0, -55.0), (14.0, -55.0)] {
            fill_triangle(
                &mut buf,
                w,
                h,
                cx + ex * scale,
                cy + ey * scale,
                12.0 * scale,
                BODY,
            );
        }
        fill_ellipse(
            &mut buf,
            w,
            h,
            cx - 12.0 * scale,
            cy - 38.0 * scale,
            10.0 * scale,
            5.0 * scale,
            STRIPE,
        );
        fill_ellipse(
            &mut buf,
            w,
            h,
            cx + 12.0 * scale,
            cy - 38.0 * scale,
            10.0 * scale,
            5.0 * scale,
            STRIPE,
        );

        let eye_y = cy - 32.0 * scale;
        for ex in [-12.0, 12.0] {
            fill_circle(
                &mut buf,
                w,
                h,
                cx + ex * scale,
                eye_y,
                5.0 * scale,
                EYE,
            );
        }
        fill_circle(&mut buf, w, h, cx, cy - 22.0 * scale, 4.0 * scale, NOSE);

        for side in [-1.0, 1.0] {
            for i in 0..3 {
                let y = cy - 20.0 * scale + (i as f64 - 1.0) * 6.0 * scale;
                draw_line(
                    &mut buf,
                    w,
                    h,
                    cx + 8.0 * scale * side,
                    y,
                    cx + 35.0 * scale * side,
                    y + (i as f64 - 1.0) * 2.0,
                    WHISKER,
                );
            }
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

fn draw_line(
    buf: &mut [u32],
    w: u32,
    h: u32,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    color: u32,
) {
    let steps = ((x1 - x0).abs() + (y1 - y0).abs()).ceil() as u32;
    let steps = steps.max(1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        let xi = x.round() as i32;
        let yi = y.round() as i32;
        if xi >= 0 && yi >= 0 && (xi as u32) < w && (yi as u32) < h {
            buf[(yi as u32 * w + xi as u32) as usize] = color;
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
        assert!(buf.iter().any(|&p| p != 0xFF_1E_1E_28));
    }
}