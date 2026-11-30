//! X11 / Wayland presentation and cat rendering.

mod cat;
mod font;
mod overlay;
mod wayland;
mod x11;

use std::error::Error;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::rhythm::{BreakPresentation, Rhythm};

/// Local display mode (maps to rhythm phases).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisplayPhase {
    Small,
    Full,
}

const PHASE1_PX: u32 = 240;
const FRAME_MS: u64 = 33;

/// User input channel for rhythm (activity vs keyboard dismiss).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputKind {
    Activity,
    Keyboard,
    /// Idle seconds reported by the platform. Absence of this event is not idle.
    MeasuredIdle(u64),
}

enum Backend {
    X11(x11::X11Presenter),
    Wayland(wayland::WaylandPresenter),
}

/// Main loop: tick rhythm, show cat on phase 1 / 2, hide otherwise.
pub fn run(rhythm: &mut Rhythm) -> Result<(), Box<dyn Error>> {
    let mut backend = open_backend()?;
    let mut frame: u64 = 0;
    let small = cat::CatRenderer::new(PHASE1_PX, PHASE1_PX);
    let (mut full_w, mut full_h) = backend_screen_size(&backend);
    full_w = full_w.max(1);
    full_h = full_h.max(1);
    let mut full = cat::CatRenderer::new(full_w, full_h);

    loop {
        let now = now_secs();
        backend_poll(&mut backend, rhythm)?;
        rhythm.tick(now);
        let snap = rhythm.snapshot();
        crate::audio::sync_presentation(snap.presentation);

        let (sw, sh) = backend_screen_size(&backend);
        if sw != full_w || sh != full_h {
            full_w = sw.max(1);
            full_h = sh.max(1);
            full = cat::CatRenderer::new(full_w, full_h);
        }

        match snap.presentation {
            BreakPresentation::None => {
                backend_sync(&mut backend, snap.presentation, &[])?;
            }
            BreakPresentation::Phase1 => {
                let mut pixels = small.render(frame);
                overlay::draw_break_captions(&mut pixels, PHASE1_PX, PHASE1_PX, &snap);
                backend_sync(&mut backend, snap.presentation, &pixels)?;
            }
            BreakPresentation::Phase2 => {
                let mut pixels = full.render(frame);
                overlay::draw_break_captions(&mut pixels, full_w, full_h, &snap);
                backend_sync(&mut backend, snap.presentation, &pixels)?;
            }
        }

        frame = frame.wrapping_add(1);
        thread::sleep(Duration::from_millis(FRAME_MS));
    }
}

fn open_backend() -> Result<Backend, Box<dyn Error>> {
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        match wayland::WaylandPresenter::try_connect() {
            Ok(wl) => return Ok(Backend::Wayland(wl)),
            Err(e) => {
                eprintln!(
                    "purr-pause: Wayland presentation unavailable ({e}); \
                     falling back to X11. GNOME Wayland without wlr-layer-shell \
                     and idle-notify is a known gap (SPEC §5)."
                );
            }
        }
    }
    Ok(Backend::X11(x11::X11Presenter::connect()?))
}

fn backend_screen_size(backend: &Backend) -> (u32, u32) {
    match backend {
        Backend::X11(x) => x.screen_size(),
        Backend::Wayland(w) => w.screen_size(),
    }
}

fn backend_poll(backend: &mut Backend, rhythm: &mut Rhythm) -> Result<(), Box<dyn Error>> {
    match backend {
        Backend::X11(x) => x.poll_events(|kind, at| apply_input(rhythm, kind, at))?,
        Backend::Wayland(w) => w.poll_events(|kind, at| apply_input(rhythm, kind, at))?,
    }
    Ok(())
}

fn backend_sync(
    backend: &mut Backend,
    phase: BreakPresentation,
    pixels: &[u32],
) -> Result<(), Box<dyn Error>> {
    match backend {
        Backend::X11(x) => x.sync(phase, pixels).map_err(|e| e.into()),
        Backend::Wayland(w) => w.sync(phase, pixels).map_err(|e| e.into()),
    }
}

fn apply_input(rhythm: &mut Rhythm, kind: InputKind, at: u64) {
    match kind {
        InputKind::Activity => rhythm.record_activity(at),
        InputKind::Keyboard => rhythm.record_keyboard(at),
        InputKind::MeasuredIdle(secs) => {
            rhythm.note_measured_idle(secs);
            if secs == 0 {
                rhythm.record_activity(at);
            }
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::cat::CatRenderer;

    #[test]
    fn cat_renders_both_sizes() {
        let a = CatRenderer::new(240, 240).render(0);
        let b = CatRenderer::new(1920, 1080).render(0);
        assert_eq!(a.len(), 240 * 240);
        assert_eq!(b.len(), 1920 * 1080);
    }
}