//! X11 presentation: override-redirect (phase 1) and fullscreen (phase 2).

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::CURRENT_TIME;
use x11rb::errors::{ConnectionError, ReplyOrIdError};
use x11rb::protocol::screensaver::ConnectionExt as ScreenSaverExt;
use x11rb::protocol::shape;
use x11rb::protocol::xproto::{
    self, Atom, AtomEnum, BackingStore, ChangeWindowAttributesAux, ClipOrdering,
    ConfigureWindowAux, ConnectionExt as _, EventMask, GrabMode, GrabStatus, ImageFormat,
    InputFocus, Rectangle, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use crate::present::{DisplayPhase, InputKind};
use crate::rhythm::BreakPresentation;

const PHASE1_SIZE: u16 = 240;
const PUT_IMAGE_HEADER_BYTES: usize = 24;

pub struct X11Presenter {
    conn: RustConnection,
    root: Window,
    depth: u8,
    visual: xproto::Visualid,
    screen_w: u16,
    screen_h: u16,
    win: Option<Window>,
    gc: Option<xproto::Gcontext>,
    atoms: X11Atoms,
    mode: Option<DisplayPhase>,
    visible: bool,
    screensaver_ok: bool,
    root_watch: bool,
    warned_no_idle: bool,
    grabbed: bool,
    /// Server pixmap layout. Depth 24 is almost always 32 bits per pixel.
    image: ImageLayout,
    small_x: i16,
    small_y: i16,
    shape_ok: bool,
    shape_warned: bool,
}

struct ImageLayout {
    bytes_per_pixel: usize,
    stride_pad: usize,
    lsb_first: bool,
    red_mask: u32,
    green_mask: u32,
    blue_mask: u32,
}

struct X11Atoms {
    wm_state: Atom,
    wm_state_fullscreen: Atom,
}

impl X11Presenter {
    pub fn connect() -> Result<Self, ConnectError> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| ConnectError::Message(e.to_string()))?;
        let setup = conn.setup();
        let screen = &setup.roots[screen_num];
        let root = screen.root;
        let screen_w = screen.width_in_pixels;
        let screen_h = screen.height_in_pixels;
        let depth = screen.root_depth;
        let visual = screen.root_visual;

        let atoms = X11Atoms {
            wm_state: intern_atom(&conn, b"_NET_WM_STATE")?,
            wm_state_fullscreen: intern_atom(&conn, b"_NET_WM_STATE_FULLSCREEN")?,
        };

        let screensaver_ok = screensaver_replies(&conn, root);
        let root_watch = if screensaver_ok {
            false
        } else {
            watch_root_input(&conn, root)
        };
        let image = image_layout(setup, screen, depth, visual)?;
        let shape_ok = shape::query_version(&conn)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some();

        Ok(Self {
            conn,
            root,
            depth,
            visual,
            screen_w,
            screen_h,
            win: None,
            gc: None,
            atoms,
            mode: None,
            visible: false,
            screensaver_ok,
            root_watch,
            warned_no_idle: false,
            grabbed: false,
            image,
            small_x: screen_w.saturating_sub(PHASE1_SIZE + 24) as i16,
            small_y: screen_h.saturating_sub(PHASE1_SIZE) as i16,
            shape_ok,
            shape_warned: false,
        })
    }

    /// Next small-window origin. The walk loop calls this every frame.
    pub fn set_small_origin(&mut self, x: i16, y: i16) {
        self.small_x = x.max(0);
        self.small_y = y.max(0);
    }

    pub fn screen_size(&self) -> (u32, u32) {
        (self.screen_w as u32, self.screen_h as u32)
    }

    pub fn poll_events<F>(&mut self, mut on_event: F) -> io::Result<()>
    where
        F: FnMut(InputKind, u64),
    {
        let now = now_secs();
        self.poll_global_activity(now, &mut on_event);
        loop {
            match self.conn.poll_for_event() {
                Ok(Some(event)) => match event {
                    Event::KeyPress(_) => on_event(InputKind::Keyboard, now),
                    Event::ButtonPress(ev) => on_event(
                        InputKind::Pointer {
                            x: ev.event_x,
                            y: ev.event_y,
                        },
                        now,
                    ),
                    Event::MotionNotify(_) => on_event(InputKind::Activity, now),
                    Event::Expose(_) => {}
                    Event::MapNotify(ev) => {
                        // The WM maps a managed fullscreen window after CreateWindow
                        // returns. A grab before that MapNotify fails, so keys never arrive.
                        if self.mode == Some(DisplayPhase::Full)
                            && self.win == Some(ev.window)
                            && !self.grabbed
                        {
                            self.focus_and_grab_full(ev.window);
                        }
                    }
                    _ => {}
                },
                Ok(None) => break,
                Err(_) => break,
            }
        }
        Ok(())
    }

    fn poll_global_activity<F>(&mut self, now: u64, on_event: &mut F)
    where
        F: FnMut(InputKind, u64),
    {
        if self.screensaver_ok {
            match self.conn.screensaver_query_info(self.root) {
                Ok(cookie) => match cookie.reply() {
                    Ok(info) => {
                        on_event(
                            InputKind::MeasuredIdle(u64::from(info.ms_since_user_input) / 1000),
                            now,
                        );
                        return;
                    }
                    Err(_) => self.screensaver_ok = false,
                },
                Err(_) => self.screensaver_ok = false,
            }
        }
        if !self.root_watch {
            self.root_watch = watch_root_input(&self.conn, self.root);
        }
        if !self.screensaver_ok && !self.root_watch && !self.warned_no_idle {
            self.warned_no_idle = true;
            eprintln!(
                "purr-pause: X11 has no MIT-SCREEN-SAVER and root input could not be selected; \
                 idle reset is off, the work timer still reaches a break"
            );
        }
    }

    pub fn sync(&mut self, phase: BreakPresentation, pixels: &[u32]) -> Result<(), PresentError> {
        match phase {
            BreakPresentation::None => {
                self.hide();
                return Ok(());
            }
            BreakPresentation::Phase1 => self.ensure_window(DisplayPhase::Small)?,
            BreakPresentation::Phase2 => self.ensure_window(DisplayPhase::Full)?,
        }
        self.blit(pixels)?;
        self.conn.flush().map_err(conn_err)?;
        Ok(())
    }

    fn ensure_window(&mut self, mode: DisplayPhase) -> Result<(), PresentError> {
        if self.win.is_some() && self.mode == Some(mode) {
            if mode == DisplayPhase::Small {
                if let Some(win) = self.win {
                    let aux = ConfigureWindowAux::new()
                        .x(i32::from(self.small_x))
                        .y(i32::from(self.small_y));
                    let _ = self.conn.configure_window(win, &aux);
                }
            }
            if !self.visible {
                if let Some(win) = self.win {
                    self.conn.map_window(win).map_err(conn_err)?;
                    self.visible = true;
                    if mode == DisplayPhase::Full {
                        self.focus_and_grab_full(win);
                    }
                }
            }
            return Ok(());
        }

        if let Some(win) = self.win.take() {
            self.release_keyboard_grab();
            let _ = self.conn.destroy_window(win);
        }
        self.gc = None;

        let (w, h, x, y, override_redirect) = match mode {
            DisplayPhase::Small => {
                (PHASE1_SIZE, PHASE1_SIZE, self.small_x, self.small_y, 1u32)
            }
            DisplayPhase::Full => (self.screen_w, self.screen_h, 0, 0, 0u32),
        };

        let win = self.conn.generate_id().map_err(id_err)?;
        let aux = xproto::CreateWindowAux::new()
            .background_pixmap(Some(0u32))
            .border_pixel(0)
            .backing_store(BackingStore::WHEN_MAPPED)
            .override_redirect(override_redirect)
            .event_mask(
                EventMask::KEY_PRESS
                    | EventMask::BUTTON_PRESS
                    | EventMask::STRUCTURE_NOTIFY
                    | EventMask::EXPOSURE,
            );

        self.conn
            .create_window(
                self.depth,
                win,
                self.root,
                x,
                y,
                w,
                h,
                0,
                WindowClass::INPUT_OUTPUT,
                self.visual,
                &aux,
            )
            .map_err(conn_err)?;
        set_wm_identity(&self.conn, win)?;

        if mode == DisplayPhase::Full {
            let atom_bytes = self.atoms.wm_state_fullscreen.to_ne_bytes();
            xproto::change_property(
                &self.conn,
                xproto::PropMode::REPLACE,
                win,
                self.atoms.wm_state,
                AtomEnum::ATOM,
                32,
                1,
                &atom_bytes,
            )
            .map_err(conn_err)?;
        }

        let gc = self.conn.generate_id().map_err(id_err)?;
        self.conn
            .create_gc(gc, win, &xproto::CreateGCAux::new())
            .map_err(conn_err)?;

        self.conn.map_window(win).map_err(conn_err)?;
        if mode == DisplayPhase::Full {
            self.focus_and_grab_full(win);
        }
        self.win = Some(win);
        self.gc = Some(gc);
        self.mode = Some(mode);
        self.visible = true;
        Ok(())
    }

    fn focus_and_grab_full(&mut self, win: Window) {
        let time = CURRENT_TIME;
        if let Ok(cookie) = self
            .conn
            .set_input_focus(InputFocus::PARENT, win, time)
        {
            let _ = cookie.check();
        }
        self.grabbed = false;
        match self.conn.grab_keyboard(false, win, time, GrabMode::ASYNC, GrabMode::ASYNC) {
            Ok(cookie) => {
                if let Ok(reply) = cookie.reply() {
                    self.grabbed = reply.status == GrabStatus::SUCCESS;
                }
            }
            Err(_) => {}
        }
    }

    fn release_keyboard_grab(&mut self) {
        if self.grabbed {
            let _ = self.conn.ungrab_keyboard(CURRENT_TIME);
            self.grabbed = false;
        }
    }

    fn hide(&mut self) {
        self.release_keyboard_grab();
        if let Some(win) = self.win {
            let _ = self.conn.unmap_window(win);
            self.visible = false;
        }
    }

    fn blit(&mut self, pixels: &[u32]) -> Result<(), PresentError> {
        let win = self.win.ok_or(PresentError::NoWindow)?;
        let gc = self.gc.ok_or(PresentError::NoWindow)?;
        let mode = self.mode.ok_or(PresentError::NoWindow)?;
        let (w, h) = match mode {
            DisplayPhase::Small => (PHASE1_SIZE, PHASE1_SIZE),
            DisplayPhase::Full => (self.screen_w, self.screen_h),
        };
        let pixel_count = w as usize * h as usize;
        if pixels.len() < pixel_count {
            return Err(PresentError::BufferSize);
        }

        let bpp = self.image.bytes_per_pixel;
        let stride = padded_stride(w as usize * bpp, self.image.stride_pad);
        let mut data = vec![0u8; stride * h as usize];
        for (i, &px) in pixels[..pixel_count].iter().enumerate() {
            let y = i / w as usize;
            let x = i % w as usize;
            let off = y * stride + x * bpp;
            data[off..off + bpp].copy_from_slice(&pack_pixel(px, &self.image)[..bpp]);
        }

        self.conn.prefetch_maximum_request_bytes();
        let max_bytes = self.conn.maximum_request_bytes();
        let rows_per_strip = put_image_strip_rows(stride, max_bytes).ok_or_else(|| {
            PresentError::Message(format!(
                "X11 PutImage: stride {stride} bytes exceeds max request payload \
                 ({} bytes after header)",
                max_bytes.saturating_sub(PUT_IMAGE_HEADER_BYTES)
            ))
        })?;

        let total_h = h as usize;
        let mut y = 0usize;
        while y < total_h {
            let strip_h = rows_per_strip.min(total_h - y);
            let byte_off = y * stride;
            let strip_data = &data[byte_off..byte_off + strip_h * stride];
            let cookie = xproto::put_image(
                &self.conn,
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                w,
                strip_h as u16,
                0,
                y as i16,
                0,
                self.depth,
                strip_data,
            )
            .map_err(conn_err)?;
            cookie
                .check()
                .map_err(|e| PresentError::Message(e.to_string()))?;
            y += strip_h;
        }
        if mode == DisplayPhase::Small {
            self.apply_small_shape(win, &pixels[..pixel_count], w, h)?;
        }
        Ok(())
    }

    fn apply_small_shape(
        &mut self,
        win: Window,
        pixels: &[u32],
        w: u16,
        h: u16,
    ) -> Result<(), PresentError> {
        if !self.shape_ok {
            if !self.shape_warned {
                self.shape_warned = true;
                eprintln!(
                    "purr-pause: XShape is missing; the small window stays a rectangle"
                );
            }
            return Ok(());
        }
        let rects = opaque_rects(pixels, u32::from(w), u32::from(h));
        if rects.is_empty() {
            return Ok(());
        }
        const CHUNK: usize = 2000;
        for (i, chunk) in rects.chunks(CHUNK).enumerate() {
            let op = if i == 0 {
                shape::SO::SET
            } else {
                shape::SO::UNION
            };
            shape::rectangles(
                &self.conn,
                op,
                shape::SK::BOUNDING,
                ClipOrdering::Y_SORTED,
                win,
                0,
                0,
                chunk,
            )
            .map_err(conn_err)?
            .check()
            .map_err(|e| PresentError::Message(e.to_string()))?;
        }
        Ok(())
    }
}

fn opaque_rects(pixels: &[u32], w: u32, h: u32) -> Vec<Rectangle> {
    let mut out = Vec::new();
    if w == 0 || h == 0 || pixels.len() < (w as usize) * (h as usize) {
        return out;
    }
    for y in 0..h {
        let mut x = 0u32;
        while x < w {
            while x < w && pixels[(y * w + x) as usize] >> 24 == 0 {
                x += 1;
            }
            let start = x;
            while x < w && pixels[(y * w + x) as usize] >> 24 != 0 {
                x += 1;
            }
            if x > start {
                out.push(Rectangle {
                    x: start as i16,
                    y: y as i16,
                    width: (x - start) as u16,
                    height: 1,
                });
            }
        }
    }
    out
}

fn image_layout(
    setup: &x11rb::protocol::xproto::Setup,
    screen: &x11rb::protocol::xproto::Screen,
    depth: u8,
    visual: xproto::Visualid,
) -> Result<ImageLayout, ConnectError> {
    let format = setup
        .pixmap_formats
        .iter()
        .find(|fmt| fmt.depth == depth)
        .ok_or_else(|| ConnectError::Message(format!("no pixmap format for depth {depth}")))?;
    let (red_mask, green_mask, blue_mask) = screen
        .allowed_depths
        .iter()
        .flat_map(|d| d.visuals.iter())
        .find(|vis| vis.visual_id == visual)
        .map(|vis| (vis.red_mask, vis.green_mask, vis.blue_mask))
        .ok_or_else(|| ConnectError::Message(String::from("root visual has no channel masks")))?;
    let bits = u32::from(format.bits_per_pixel);
    if bits == 0 || bits > 32 || bits % 8 != 0 {
        return Err(ConnectError::Message(format!(
            "unsupported bits_per_pixel {bits} for depth {depth}"
        )));
    }
    Ok(ImageLayout {
        bytes_per_pixel: (bits / 8) as usize,
        stride_pad: usize::from(format.scanline_pad / 8).max(1),
        lsb_first: setup.image_byte_order == xproto::ImageOrder::LSB_FIRST,
        red_mask,
        green_mask,
        blue_mask,
    })
}

fn padded_stride(raw: usize, pad: usize) -> usize {
    raw.div_ceil(pad) * pad
}

/// Rows per PutImage strip so `header + rows * stride` fits in the server limit.
fn put_image_strip_rows(stride: usize, max_request_bytes: usize) -> Option<usize> {
    let budget = max_request_bytes.saturating_sub(PUT_IMAGE_HEADER_BYTES);
    if stride > budget {
        return None;
    }
    Some((budget / stride).max(1))
}

fn pack_pixel(argb: u32, layout: &ImageLayout) -> [u8; 4] {
    let r = (argb >> 16) & 0xFF;
    let g = (argb >> 8) & 0xFF;
    let b = argb & 0xFF;
    let masks = layout.red_mask | layout.green_mask | layout.blue_mask;
    let width_bits = (layout.bytes_per_pixel * 8) as u32;
    let all_bits = if width_bits >= 32 {
        u32::MAX
    } else {
        (1u32 << width_bits) - 1
    };
    let unused = all_bits & !masks;
    let pixel = channel_into(r, layout.red_mask)
        | channel_into(g, layout.green_mask)
        | channel_into(b, layout.blue_mask)
        | unused;
    if layout.lsb_first {
        pixel.to_le_bytes()
    } else {
        pixel.to_be_bytes()
    }
}

fn channel_into(value: u32, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let scaled = if bits >= 8 {
        value << (bits - 8)
    } else {
        value >> (8 - bits)
    };
    (scaled << shift) & mask
}

fn screensaver_replies(conn: &RustConnection, root: Window) -> bool {
    match conn.screensaver_query_info(root) {
        Ok(cookie) => cookie.reply().is_ok(),
        Err(_) => false,
    }
}

fn watch_root_input(conn: &RustConnection, root: Window) -> bool {
    let aux = ChangeWindowAttributesAux::new().event_mask(
        EventMask::KEY_PRESS | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION,
    );
    match conn.change_window_attributes(root, &aux) {
        Ok(cookie) => cookie.check().is_ok(),
        Err(_) => false,
    }
}

fn set_wm_identity(conn: &RustConnection, win: Window) -> Result<(), PresentError> {
    let title = b"purr-pause\0";
    let class = b"purr-pause\0purr-pause\0";
    xproto::change_property(
        conn,
        xproto::PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        8,
        title.len() as u32,
        title,
    )
    .map_err(conn_err)?;
    xproto::change_property(
        conn,
        xproto::PropMode::REPLACE,
        win,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        8,
        class.len() as u32,
        class,
    )
    .map_err(conn_err)?;
    Ok(())
}

fn intern_atom(conn: &RustConnection, name: &[u8]) -> Result<Atom, ConnectError> {
    Ok(conn
        .intern_atom(false, name)
        .map_err(|e| ConnectError::Message(e.to_string()))?
        .reply()
        .map_err(|e| ConnectError::Message(e.to_string()))?
        .atom)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug)]
pub enum ConnectError {
    Message(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::Message(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ConnectError {}

#[derive(Debug)]
pub enum PresentError {
    NoWindow,
    BufferSize,
    Message(String),
}

impl std::fmt::Display for PresentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PresentError::NoWindow => write!(f, "no X11 window"),
            PresentError::BufferSize => write!(f, "pixel buffer too small"),
            PresentError::Message(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for PresentError {}

fn conn_err(e: ConnectionError) -> PresentError {
    PresentError::Message(e.to_string())
}

fn id_err(e: ReplyOrIdError) -> PresentError {
    PresentError::Message(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_24_lsb() -> ImageLayout {
        ImageLayout {
            bytes_per_pixel: 4,
            stride_pad: 4,
            lsb_first: true,
            red_mask: 0x00ff_0000,
            green_mask: 0x0000_ff00,
            blue_mask: 0x0000_00ff,
        }
    }

    #[test]
    fn opaque_runs_skip_clear_pixels() {
        let mut pixels = vec![0u32; 8 * 2];
        pixels[1] = 0xFF_00_00_00;
        pixels[2] = 0xFF_00_00_00;
        pixels[8] = 0xFF_FF_FF_FF;
        let rects = opaque_rects(&pixels, 8, 2);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].x, 1);
        assert_eq!(rects[0].width, 2);
        assert_eq!(rects[0].y, 0);
        assert_eq!(rects[1].x, 0);
        assert_eq!(rects[1].y, 1);
        assert_eq!(rects[1].width, 1);
    }

    #[test]
    fn depth_24_lsb_packs_bgrx() {
        let packed = pack_pixel(0xFF_E8_A8_5C, &layout_24_lsb());
        assert_eq!(packed, [0x5C, 0xA8, 0xE8, 0xFF]);
    }

    #[test]
    fn pack_pixel_sets_unused_bits_opaque() {
        let packed = pack_pixel(0x00_00_00_00, &layout_24_lsb());
        assert_eq!(packed[3], 0xFF);
        let pixel = u32::from_le_bytes(packed);
        assert_eq!(pixel & 0xFF00_0000, 0xFF00_0000);
    }

    #[test]
    fn stride_rounds_up_to_scanline_pad() {
        assert_eq!(padded_stride(240 * 4, 4), 960);
        assert_eq!(padded_stride(3, 4), 4);
    }

    #[test]
    fn put_image_strip_rows_fits_request_limit() {
        let stride = 960usize;
        let max = 262_140usize;
        let rows = put_image_strip_rows(stride, max).expect("one row must fit");
        assert!(rows >= 1);
        assert!(PUT_IMAGE_HEADER_BYTES + rows * stride <= max);
    }

    #[test]
    fn put_image_strip_rows_at_least_one_when_budget_allows() {
        let rows = put_image_strip_rows(4, usize::MAX).expect("stride fits");
        assert!(rows >= 1);
    }

    #[test]
    fn put_image_strip_rows_none_when_stride_too_large() {
        assert!(put_image_strip_rows(300_000, 262_144).is_none());
    }

    #[test]
    fn live_x11_shape_accepts_one_rect() {
        if std::env::var_os("PURR_PAUSE_X11_PROBE").is_none() {
            return;
        }
        let mut presenter = X11Presenter::connect().expect("X11 connect");
        assert!(presenter.shape_ok, "this display must offer XShape");
        presenter.set_small_origin(40, 40);
        presenter
            .ensure_window(DisplayPhase::Small)
            .expect("small window");
        let win = presenter.win.expect("window");
        let mut pixels = vec![0u32; 240 * 240];
        pixels[240 * 20 + 20] = 0xFF_00_00_00;
        presenter
            .apply_small_shape(win, &pixels, 240, 240)
            .expect("shape");
        let reply = shape::query_extents(&presenter.conn, win)
            .expect("query")
            .reply()
            .expect("reply");
        assert!(reply.bounding_shaped);
        let _ = presenter.conn.destroy_window(win);
        let _ = presenter.conn.flush();
    }

    #[test]
    fn live_x11_put_image_roundtrip() {
        if std::env::var_os("PURR_PAUSE_X11_PROBE").is_none() {
            return;
        }
        let presenter = X11Presenter::connect().expect("X11 connect");
        let (w, h) = (presenter.screen_w, presenter.screen_h);
        let color = 0xFF_E8_A8_5Cu32;
        let bpp = presenter.image.bytes_per_pixel;
        let stride = padded_stride(w as usize * bpp, presenter.image.stride_pad);
        let packed = pack_pixel(color, &presenter.image);
        let mut data = vec![0u8; stride * h as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let off = y * stride + x * bpp;
                data[off..off + bpp].copy_from_slice(&packed[..bpp]);
            }
        }
        presenter.conn.prefetch_maximum_request_bytes();
        let max_bytes = presenter.conn.maximum_request_bytes();
        let rows_per_strip = put_image_strip_rows(stride, max_bytes)
            .expect("fullscreen stride must fit in one PutImage row");
        let pix = presenter.conn.generate_id().expect("pixmap id");
        presenter
            .conn
            .create_pixmap(presenter.depth, pix, presenter.root, w, h)
            .expect("create_pixmap")
            .check()
            .expect("create_pixmap check");
        let gc = presenter.conn.generate_id().expect("gc id");
        presenter
            .conn
            .create_gc(gc, pix, &xproto::CreateGCAux::new())
            .expect("create_gc")
            .check()
            .expect("create_gc check");
        let mut y = 0usize;
        let total_h = h as usize;
        while y < total_h {
            let strip_h = rows_per_strip.min(total_h - y);
            let byte_off = y * stride;
            let cookie = xproto::put_image(
                &presenter.conn,
                ImageFormat::Z_PIXMAP,
                pix,
                gc,
                w,
                strip_h as u16,
                0,
                y as i16,
                0,
                presenter.depth,
                &data[byte_off..byte_off + strip_h * stride],
            )
            .expect("put_image");
            cookie.check().expect("put_image check");
            y += strip_h;
        }
        let reply = presenter
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                pix,
                (w / 2) as i16,
                (h / 2) as i16,
                1,
                1,
                u32::MAX,
            )
            .expect("get_image")
            .reply()
            .expect("get_image reply");
        let mut raw = [0u8; 4];
        raw[..bpp.min(reply.data.len())].copy_from_slice(&reply.data[..bpp.min(reply.data.len())]);
        let got = if presenter.image.lsb_first {
            u32::from_le_bytes(raw)
        } else {
            u32::from_be_bytes(raw)
        };
        let masks = presenter.image.red_mask
            | presenter.image.green_mask
            | presenter.image.blue_mask;
        let expect = if presenter.image.lsb_first {
            u32::from_le_bytes(packed)
        } else {
            u32::from_be_bytes(packed)
        };
        assert_eq!(
            got & masks,
            expect & masks,
            "fullscreen pixmap {w}x{h} pixel {got:#x} != {expect:#x}, max request {max_bytes}, rows/strip {rows_per_strip}"
        );
        let _ = presenter.conn.free_gc(gc);
        let _ = presenter.conn.free_pixmap(pix);
        let _ = presenter.conn.flush();
    }
}
