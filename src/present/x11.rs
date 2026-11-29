//! X11 presentation: override-redirect (phase 1) and fullscreen (phase 2).

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyOrIdError};
use x11rb::protocol::screensaver::ConnectionExt as ScreenSaverExt;
use x11rb::protocol::xproto::{
    self, Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, ImageFormat,
    Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use crate::present::{DisplayPhase, InputKind};
use crate::rhythm::BreakPresentation;

const PHASE1_SIZE: u16 = 240;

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
        })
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
                    Event::ButtonPress(_) | Event::MotionNotify(_) => {
                        on_event(InputKind::Activity, now)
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
            if !self.visible {
                if let Some(win) = self.win {
                    self.conn.map_window(win).map_err(conn_err)?;
                    self.visible = true;
                }
            }
            return Ok(());
        }

        if let Some(win) = self.win.take() {
            let _ = self.conn.destroy_window(win);
        }
        self.gc = None;

        let (w, h, x, y, override_redirect) = match mode {
            DisplayPhase::Small => {
                let margin = 24i16;
                let x = (self.screen_w as i16)
                    .saturating_sub(PHASE1_SIZE as i16 + margin)
                    .max(0);
                (PHASE1_SIZE, PHASE1_SIZE, x, margin, 1u32)
            }
            DisplayPhase::Full => (self.screen_w, self.screen_h, 0, 0, 0u32),
        };

        let win = self.conn.generate_id().map_err(id_err)?;
        let aux = xproto::CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .override_redirect(override_redirect)
            .event_mask(
                EventMask::KEY_PRESS
                    | EventMask::BUTTON_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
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
        self.win = Some(win);
        self.gc = Some(gc);
        self.mode = Some(mode);
        self.visible = true;
        Ok(())
    }

    fn hide(&mut self) {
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

        let bpp = if self.depth > 24 { 4usize } else { 3usize };
        let mut data = vec![0u8; pixel_count * bpp];
        for (i, &px) in pixels[..pixel_count].iter().enumerate() {
            let [b, g, r, a] = argb_to_x11(px, bpp);
            let off = i * bpp;
            data[off] = b;
            data[off + 1] = g;
            data[off + 2] = r;
            if bpp == 4 {
                data[off + 3] = a;
            }
        }

        xproto::put_image(
            &self.conn,
            ImageFormat::Z_PIXMAP,
            win,
            gc,
            w,
            h,
            0,
            0,
            0,
            self.depth,
            &data,
        )
        .map_err(conn_err)?;
        Ok(())
    }
}

fn argb_to_x11(argb: u32, bpp: usize) -> [u8; 4] {
    let r = ((argb >> 16) & 0xFF) as u8;
    let g = ((argb >> 8) & 0xFF) as u8;
    let b = (argb & 0xFF) as u8;
    let a = if bpp == 4 { 0xFF } else { 0xFF };
    [b, g, r, a]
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
