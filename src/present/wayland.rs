//! Wayland wlr-layer-shell + ext-idle-notify (X11 fallback when globals are missing).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, Write};
use std::os::unix::io::AsFd;
use std::time::{SystemTime, UNIX_EPOCH};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_registry, wl_seat,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use crate::present::{DisplayPhase, InputKind};
use crate::rhythm::BreakPresentation;

const PHASE1_SIZE: i32 = 240;

pub struct WaylandPresenter {
    queue: EventQueue<WlState>,
    qh: QueueHandle<WlState>,
    state: WlState,
}

struct WlState {
    compositor: wl_compositor::WlCompositor,
    shm: WlShm,
    layer_shell: ZwlrLayerShellV1,
    idle_notifier: Option<ExtIdleNotifierV1>,
    seat: Option<wl_seat::WlSeat>,
    phase_small: Option<WlSurfaceBundle>,
    phase_full: Option<WlSurfaceBundle>,
    layer_userdata: HashMap<u32, DisplayPhase>, // object protocol id
    visible: Option<DisplayPhase>,
    activity_pending: bool,
    keyboard_pending: bool,
    full_screen: (u32, u32),
    configured_dims: HashMap<u32, (i32, i32)>,
}

struct WlSurfaceBundle {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    shm_file: File,
}

impl WaylandPresenter {
    pub fn try_connect() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let (globals, event_queue) =
            registry_queue_init(&conn).map_err(|e| format!("registry: {e:?}"))?;
        let qh = event_queue.handle();

        let compositor = globals
            .bind(&qh, 1..=6, ())
            .map_err(|e| format!("no wl_compositor: {e}"))?;
        let shm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("no wl_shm: {e}"))?;
        let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ()).map_err(|_| {
            "wlr-layer-shell unavailable (GNOME Wayland without layer-shell is a known gap)"
                .to_string()
        })?;
        let idle_notifier: Option<ExtIdleNotifierV1> = globals.bind(&qh, 1..=2, ()).ok();
        let seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=9, ()).ok();

        let mut presenter = Self {
            queue: event_queue,
            qh,
            state: WlState {
                compositor,
                shm,
                layer_shell,
                idle_notifier,
                seat,
                phase_small: None,
                phase_full: None,
                layer_userdata: HashMap::new(),
                visible: None,
                activity_pending: false,
                keyboard_pending: false,
                full_screen: (1920, 1080),
                configured_dims: HashMap::new(),
            },
        };
        presenter.setup_idle_notifier();
        if let Some(seat) = &presenter.state.seat {
            seat.get_keyboard(&presenter.qh, ());
        }
        Ok(presenter)
    }

    fn setup_idle_notifier(&mut self) {
        if let (Some(notifier), Some(seat)) =
            (&self.state.idle_notifier, &self.state.seat)
        {
            let _ = notifier.get_idle_notification(1000, seat, &self.qh, ());
        }
    }

    pub fn screen_size(&self) -> (u32, u32) {
        self.state.full_screen
    }

    pub fn poll_events<F>(&mut self, mut on_event: F) -> std::io::Result<()>
    where
        F: FnMut(InputKind, u64),
    {
        let _ = self
            .queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| std::io::Error::other(e.to_string()));
        let now = now_secs();
        if self.state.activity_pending {
            self.state.activity_pending = false;
            on_event(InputKind::Activity, now);
        }
        if self.state.keyboard_pending {
            self.state.keyboard_pending = false;
            on_event(InputKind::Keyboard, now);
        }
        Ok(())
    }

    pub fn sync(&mut self, phase: BreakPresentation, pixels: &[u32]) -> Result<(), String> {
        match phase {
            BreakPresentation::None => {
                self.hide_surfaces();
                self.state.visible = None;
                return Ok(());
            }
            BreakPresentation::Phase1 => {
                self.ensure_surface(DisplayPhase::Small)?;
                self.frame_surface(DisplayPhase::Small, pixels)?;
            }
            BreakPresentation::Phase2 => {
                self.ensure_surface(DisplayPhase::Full)?;
                self.frame_surface(DisplayPhase::Full, pixels)?;
            }
        }
        self.state.visible = Some(match phase {
            BreakPresentation::Phase1 => DisplayPhase::Small,
            BreakPresentation::Phase2 => DisplayPhase::Full,
            BreakPresentation::None => unreachable!(),
        });
        let _ = self
            .queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| e.to_string());
        Ok(())
    }

    fn hide_surfaces(&mut self) {
        for phase in [DisplayPhase::Small, DisplayPhase::Full] {
            let bundle = match phase {
                DisplayPhase::Small => self.state.phase_small.take(),
                DisplayPhase::Full => self.state.phase_full.take(),
            };
            if let Some(b) = bundle {
                b.surface.attach(None, 0, 0);
                b.surface.commit();
                b.layer.destroy();
                b.surface.destroy();
            }
        }
        let _ = self
            .queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| e.to_string());
    }

    fn ensure_surface(&mut self, mode: DisplayPhase) -> Result<(), String> {
        let missing = match mode {
            DisplayPhase::Small => self.state.phase_small.is_none(),
            DisplayPhase::Full => self.state.phase_full.is_none(),
        };
        if !missing {
            return Ok(());
        }

        let surface = self.state.compositor.create_surface(&self.qh, ());
        let layer = self.state.layer_shell.get_layer_surface(
            &surface,
            None,
            Layer::Overlay,
            match mode {
                DisplayPhase::Small => "purr-pause-small".to_string(),
                DisplayPhase::Full => "purr-pause-full".to_string(),
            },
            &self.qh,
            (),
        );
        let id = layer.id().protocol_id();
        self.state.layer_userdata.insert(id, mode);

        let anchor = match mode {
            DisplayPhase::Small => Anchor::Bottom | Anchor::Right,
            DisplayPhase::Full => {
                Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right
            }
        };
        layer.set_anchor(anchor);
        let kb = match mode {
            DisplayPhase::Small => KeyboardInteractivity::None,
            DisplayPhase::Full => KeyboardInteractivity::Exclusive,
        };
        layer.set_keyboard_interactivity(kb);
        layer.set_exclusive_zone(0);
        let margin = match mode {
            DisplayPhase::Small => (24, 24, 24, 24),
            DisplayPhase::Full => (0, 0, 0, 0),
        };
        layer.set_margin(margin.0, margin.1, margin.2, margin.3);
        let (w, h) = match mode {
            DisplayPhase::Small => (PHASE1_SIZE, PHASE1_SIZE),
            DisplayPhase::Full => {
                let (fw, fh) = self.state.full_screen;
                (fw as i32, fh as i32)
            }
        };
        layer.set_size(w as u32, h as u32);

        surface.commit();

        let file = tempfile::tempfile().map_err(|e| e.to_string())?;
        let bundle = WlSurfaceBundle {
            surface,
            layer,
            shm_file: file,
        };
        match mode {
            DisplayPhase::Small => self.state.phase_small = Some(bundle),
            DisplayPhase::Full => self.state.phase_full = Some(bundle),
        }
        Ok(())
    }

    fn frame_surface(&mut self, mode: DisplayPhase, pixels: &[u32]) -> Result<(), String> {
        let bundle = match mode {
            DisplayPhase::Small => self.state.phase_small.as_mut(),
            DisplayPhase::Full => self.state.phase_full.as_mut(),
        }
        .ok_or("Wayland surface missing")?;

        let layer_id = bundle.layer.id().protocol_id();
        let (w, h) = self.state.configured_dims.get(&layer_id).copied().unwrap_or(
            match mode {
                DisplayPhase::Small => (PHASE1_SIZE, PHASE1_SIZE),
                DisplayPhase::Full => {
                    let (fw, fh) = self.state.full_screen;
                    (fw as i32, fh as i32)
                }
            },
        );
        if mode == DisplayPhase::Full {
            self.state.full_screen = (w as u32, h as u32);
        }

        let frame = pixels_to_argb8888(pixels, w as usize, h as usize)?;
        bundle.shm_file.set_len(0).ok();
        bundle.shm_file.set_len(frame.len() as u64).map_err(|e| e.to_string())?;
        bundle.shm_file.rewind().map_err(|e| e.to_string())?;
        bundle
            .shm_file
            .write_all(&frame)
            .map_err(|e| e.to_string())?;

        let pool = self.state.shm.create_pool(
            bundle.shm_file.as_fd(),
            frame.len() as i32,
            &self.qh,
            (),
        );
        let buffer = pool.create_buffer(
            0,
            w,
            h,
            w * 4,
            wl_shm::Format::Argb8888,
            &self.qh,
            (),
        );
        bundle.surface.attach(Some(&buffer), 0, 0);
        bundle.surface.damage_buffer(0, 0, w, h);
        bundle.surface.commit();
        buffer.destroy();
        pool.destroy();
        Ok(())
    }
}

fn pixels_to_argb8888(pixels: &[u32], w: usize, h: usize) -> Result<Vec<u8>, String> {
    if pixels.len() < w * h {
        return Err("pixel buffer too small".into());
    }
    let mut out = vec![0u8; w * h * 4];
    for (i, &px) in pixels[..w * h].iter().enumerate() {
        let off = i * 4;
        out[off] = (px & 0xFF) as u8;
        out[off + 1] = ((px >> 8) & 0xFF) as u8;
        out[off + 2] = ((px >> 16) & 0xFF) as u8;
        out[off + 3] = 0xFF;
    }
    Ok(out)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

delegate_noop!(WlState: ignore wl_compositor::WlCompositor);
delegate_noop!(WlState: ignore wl_shm::WlShm);
delegate_noop!(WlState: ignore WlShmPool);
delegate_noop!(WlState: ignore wl_buffer::WlBuffer);
delegate_noop!(WlState: ignore ZwlrLayerShellV1);
delegate_noop!(WlState: ignore wl_seat::WlSeat);
delegate_noop!(WlState: ignore ExtIdleNotifierV1);

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_keyboard::Event::Key { .. }) {
            state.keyboard_pending = true;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WlState {
    fn event(
        _state: &mut Self,
        _registry: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSurface, ()> for WlState {
    fn event(
        _state: &mut Self,
        _proxy: &WlSurface,
        _event: wayland_client::protocol::wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for WlState {
    fn event(
        state: &mut Self,
        proxy: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            proxy.ack_configure(serial);
            state
                .configured_dims
                .insert(proxy.id().protocol_id(), (width as i32, height as i32));
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Resumed => state.activity_pending = true,
            ext_idle_notification_v1::Event::Idled => {}
            _ => {}
        }
    }
}