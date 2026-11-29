//! Purr PCM playback (PipeWire via pipewire-alsa, else direct ALSA).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::config::Config;
use crate::rhythm::BreakPresentation;

static INSTALL: OnceLock<Mutex<PurrPlayer>> = OnceLock::new();

/// Register the process-wide player (called once from `main`).
pub fn install(player: PurrPlayer) {
    let _ = INSTALL.set(Mutex::new(player));
}

/// Phase-driven start/stop (called from the presentation loop).
pub(crate) fn sync_presentation(phase: BreakPresentation) {
    let Some(lock) = INSTALL.get() else {
        return;
    };
    if let Ok(mut player) = lock.lock() {
        player.sync_phase(phase);
    }
}

/// Looped purr; silent when disabled, no device, or not phase 2.
pub struct PurrPlayer {
    enabled: bool,
    pcm: PcmLoop,
    active: bool,
    stop: Option<Arc<AtomicBool>>,
    thread: Option<JoinHandle<()>>,
}

impl PurrPlayer {
    pub fn new(cfg: &Config) -> Self {
        let volume = cfg.purr_volume.clamp(0.0, 1.0) as f32;
        if !cfg.purr_enabled {
            return Self::silent(volume);
        }
        let pcm = match PcmLoop::from_embedded(PURR_WAV, volume) {
            Ok(p) => p,
            Err(_) => return Self::silent(volume),
        };
        if !pcm.has_output() {
            return Self::silent(volume);
        }
        Self {
            enabled: true,
            pcm,
            active: false,
            stop: None,
            thread: None,
        }
    }

    fn silent(volume: f32) -> Self {
        Self {
            enabled: false,
            pcm: PcmLoop::empty(volume),
            active: false,
            stop: None,
            thread: None,
        }
    }

    pub fn sync_phase(&mut self, phase: BreakPresentation) {
        let want = self.enabled && phase == BreakPresentation::Phase2;
        if want && !self.active {
            self.start();
        } else if !want && self.active {
            self.stop_playback();
        }
    }

    fn start(&mut self) {
        self.stop_playback();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_reader = Arc::clone(&stop);
        let pcm = self.pcm.clone_for_thread();
        let handle = thread::spawn(move || playback_thread(pcm, stop_reader));
        self.stop = Some(stop);
        self.thread = Some(handle);
        self.active = true;
    }

    fn stop_playback(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.active = false;
    }
}

impl Drop for PurrPlayer {
    fn drop(&mut self) {
        self.stop_playback();
    }
}

const PURR_WAV: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/purr.wav"));

#[derive(Clone)]
struct PcmLoop {
    samples: Arc<Vec<i16>>,
    rate: u32,
    device: String,
    volume: f32,
}

impl PcmLoop {
    fn empty(volume: f32) -> Self {
        Self {
            samples: Arc::new(Vec::new()),
            rate: 22_050,
            device: String::new(),
            volume,
        }
    }

    fn from_embedded(wav: &[u8], volume: f32) -> Result<Self, &'static str> {
        let (samples, rate) = parse_wav_pcm16_mono(wav)?;
        let device = pick_playback_device();
        Ok(Self {
            samples: Arc::new(samples),
            rate,
            device,
            volume,
        })
    }

    fn has_output(&self) -> bool {
        !self.samples.is_empty() && !self.device.is_empty()
    }

    fn clone_for_thread(&self) -> Self {
        self.clone()
    }
}

fn parse_asound_card_indices(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in text.lines() {
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        let rest = &line[i..];
        let rb = rest.as_bytes();
        let mut end = 0usize;
        while end < rb.len() && rb[end].is_ascii_digit() {
            end += 1;
        }
        if end == 0 {
            continue;
        }
        if end >= rb.len() || rb[end] != b' ' {
            continue;
        }
        let bracket = end + 1;
        if bracket >= rb.len() || rb[bracket] != b'[' {
            continue;
        }
        let Ok(idx) = rest[..end].parse::<u32>() else {
            continue;
        };
        if seen.insert(idx) {
            out.push(idx);
        }
    }
    out
}

fn read_asound_card_indices() -> Vec<u32> {
    std::fs::read_to_string("/proc/asound/cards")
        .map(|s| parse_asound_card_indices(&s))
        .unwrap_or_default()
}

fn pick_playback_device() -> String {
    let _silence = alsa_raw::ProbeErrorSilencer::install();
    if pipewire_socket_present() && alsa_device_accepts_playback("pipewire") {
        return String::from("pipewire");
    }
    if alsa_device_accepts_playback("default") {
        return String::from("default");
    }
    for idx in read_asound_card_indices() {
        let plug = format!("plughw:{idx},0");
        if alsa_device_accepts_playback(&plug) {
            return plug;
        }
        let hw = format!("hw:{idx},0");
        if alsa_device_accepts_playback(&hw) {
            return hw;
        }
    }
    String::new()
}

fn pipewire_socket_present() -> bool {
    let dir = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(d) if !d.is_empty() => d,
        _ => return false,
    };
    let sock = Path::new(&dir).join("pipewire-0");
    sock.exists()
}

fn alsa_device_accepts_playback(name: &str) -> bool {
    let Some(handle) = alsa_raw::PcmHandle::open_nonblock(name) else {
        return false;
    };
    alsa_raw::configure(&handle, 22_050, 1)
}

fn playback_thread(pcm: PcmLoop, stop: Arc<AtomicBool>) {
    let Some(handle) = alsa_raw::PcmHandle::open_blocking(&pcm.device) else {
        return;
    };
    if !alsa_raw::configure(&handle, pcm.rate, 1) {
        return;
    }
    let period = 512usize;
    let mut pos = 0usize;
    let samples = &pcm.samples;
    if samples.is_empty() {
        return;
    }

    while !stop.load(Ordering::SeqCst) {
        let mut buf = vec![0i16; period];
        for sample in &mut buf {
            let raw = samples[pos];
            pos = (pos + 1) % samples.len();
            *sample = scale_sample(raw, pcm.volume);
        }
        if !alsa_raw::write_interleaved(&handle, &buf, 1) {
            alsa_raw::prepare(&handle);
            thread::sleep(Duration::from_millis(10));
        }
    }
}

mod alsa_raw {
    use std::ffi::CString;
    use std::os::raw::c_void;
    use std::sync::OnceLock;

    #[repr(C)]
    pub struct SndPcm(c_void);

    #[repr(C)]
    struct SndPcmHwParams(c_void);

    const SND_PCM_STREAM_PLAYBACK: i32 = 0;
    const SND_PCM_NONBLOCK: i32 = 1;
    const SND_PCM_ACCESS_RW_INTERLEAVED: u32 = 3;
    const SND_PCM_FORMAT_S16_LE: i32 = 2;

    type FnErrorHandler = unsafe extern "C" fn(
        *const libc::c_char,
        i32,
        *const libc::c_char,
        i32,
        *const libc::c_char,
    );
    type FnErrorSetHandler =
        unsafe extern "C" fn(Option<FnErrorHandler>) -> Option<FnErrorHandler>;

    type FnPcmOpen = unsafe extern "C" fn(
        *mut *mut SndPcm,
        *const libc::c_char,
        i32,
        i32,
    ) -> i32;
    type FnPcmClose = unsafe extern "C" fn(*mut SndPcm) -> i32;
    type FnHwMalloc = unsafe extern "C" fn(*mut *mut SndPcmHwParams) -> i32;
    type FnHwFree = unsafe extern "C" fn(*mut SndPcmHwParams);
    type FnHwAny =
        unsafe extern "C" fn(*mut SndPcm, *mut SndPcmHwParams) -> i32;
    type FnHwAccess =
        unsafe extern "C" fn(*mut SndPcm, *mut SndPcmHwParams, u32) -> i32;
    type FnHwFormat =
        unsafe extern "C" fn(*mut SndPcm, *mut SndPcmHwParams, i32) -> i32;
    type FnHwRate =
        unsafe extern "C" fn(*mut SndPcm, *mut SndPcmHwParams, u32, i32) -> i32;
    type FnHwChannels =
        unsafe extern "C" fn(*mut SndPcm, *mut SndPcmHwParams, u32) -> i32;
    type FnHw = unsafe extern "C" fn(*mut SndPcm, *mut SndPcmHwParams) -> i32;
    type FnWrite =
        unsafe extern "C" fn(*mut SndPcm, *const c_void, libc::c_ulong) -> i64;
    type FnPrepare = unsafe extern "C" fn(*mut SndPcm) -> i32;
    type FnDrop = unsafe extern "C" fn(*mut SndPcm) -> i32;

    struct AlsaLib {
        _handle: *mut c_void,
        pcm_open: FnPcmOpen,
        pcm_close: FnPcmClose,
        hw_malloc: FnHwMalloc,
        hw_free: FnHwFree,
        hw_any: FnHwAny,
        hw_access: FnHwAccess,
        hw_format: FnHwFormat,
        hw_rate: FnHwRate,
        hw_channels: FnHwChannels,
        hw: FnHw,
        writei: FnWrite,
        prepare: FnPrepare,
        drop: FnDrop,
        error_set_handler: Option<FnErrorSetHandler>,
    }

    // Loaded once at startup; function pointers are read-only after init.
    unsafe impl Send for AlsaLib {}
    unsafe impl Sync for AlsaLib {}

    static ALSA: OnceLock<Option<AlsaLib>> = OnceLock::new();

    fn library() -> Option<&'static AlsaLib> {
        ALSA.get_or_init(load_alsa).as_ref()
    }

    fn load_alsa() -> Option<AlsaLib> {
        for soname in ["libasound.so.2", "libasound.so"] {
            if let Some(lib) = try_load(soname) {
                return Some(lib);
            }
        }
        None
    }

    fn load_sym<T>(handle: *mut c_void, name: &str) -> Option<T> {
        let cname = CString::new(name).ok()?;
        let ptr = unsafe { libc::dlsym(handle, cname.as_ptr()) };
        if ptr.is_null() {
            None
        } else {
            Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
        }
    }

    fn try_load(name: &str) -> Option<AlsaLib> {
        let cname = CString::new(name).ok()?;
        let handle = unsafe { libc::dlopen(cname.as_ptr(), libc::RTLD_LAZY) };
        if handle.is_null() {
            return None;
        }
        macro_rules! sym {
            ($ty:ty, $name:literal) => {{
                match load_sym::<$ty>(handle, $name) {
                    Some(v) => v,
                    None => {
                        unsafe { libc::dlclose(handle) };
                        return None;
                    }
                }
            }};
        }
        Some(AlsaLib {
            _handle: handle,
            pcm_open: sym!(FnPcmOpen, "snd_pcm_open"),
            pcm_close: sym!(FnPcmClose, "snd_pcm_close"),
            hw_malloc: sym!(FnHwMalloc, "snd_pcm_hw_params_malloc"),
            hw_free: sym!(FnHwFree, "snd_pcm_hw_params_free"),
            hw_any: sym!(FnHwAny, "snd_pcm_hw_params_any"),
            hw_access: sym!(FnHwAccess, "snd_pcm_hw_params_set_access"),
            hw_format: sym!(FnHwFormat, "snd_pcm_hw_params_set_format"),
            hw_rate: sym!(FnHwRate, "snd_pcm_hw_params_set_rate"),
            hw_channels: sym!(FnHwChannels, "snd_pcm_hw_params_set_channels"),
            hw: sym!(FnHw, "snd_pcm_hw_params"),
            writei: sym!(FnWrite, "snd_pcm_writei"),
            prepare: sym!(FnPrepare, "snd_pcm_prepare"),
            drop: sym!(FnDrop, "snd_pcm_drop"),
            error_set_handler: load_sym::<FnErrorSetHandler>(
                handle,
                "snd_lib_error_set_handler",
            ),
        })
    }

    unsafe extern "C" fn silent_error_handler(
        _file: *const libc::c_char,
        _line: i32,
        _function: *const libc::c_char,
        _err: i32,
        _fmt: *const libc::c_char,
    ) {
    }

    pub struct ProbeErrorSilencer {
        prev: Option<FnErrorHandler>,
    }

    impl ProbeErrorSilencer {
        pub fn install() -> Self {
            let Some(als) = library() else {
                return Self { prev: None };
            };
            let Some(set) = als.error_set_handler else {
                return Self { prev: None };
            };
            let prev = unsafe { set(Some(silent_error_handler)) };
            Self { prev }
        }
    }

    impl Drop for ProbeErrorSilencer {
        fn drop(&mut self) {
            let Some(als) = library() else {
                return;
            };
            let Some(set) = als.error_set_handler else {
                return;
            };
            unsafe {
                set(self.prev.take());
            }
        }
    }

    pub struct PcmHandle {
        ptr: *mut SndPcm,
    }

    impl PcmHandle {
        fn open(name: &str, mode: i32) -> Option<Self> {
            let als = library()?;
            let cname = CString::new(name).ok()?;
            let mut pcm: *mut SndPcm = std::ptr::null_mut();
            let rc =
                unsafe { (als.pcm_open)(&mut pcm, cname.as_ptr(), SND_PCM_STREAM_PLAYBACK, mode) };
            if rc != 0 || pcm.is_null() {
                return None;
            }
            Some(Self { ptr: pcm })
        }

        pub fn open_nonblock(name: &str) -> Option<Self> {
            Self::open(name, SND_PCM_NONBLOCK)
        }

        pub fn open_blocking(name: &str) -> Option<Self> {
            Self::open(name, 0)
        }
    }

    impl Drop for PcmHandle {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                if let Some(als) = library() {
                    unsafe {
                        let _ = (als.drop)(self.ptr);
                        let _ = (als.pcm_close)(self.ptr);
                    }
                }
            }
        }
    }

    pub fn configure(handle: &PcmHandle, rate: u32, channels: u32) -> bool {
        let Some(als) = library() else {
            return false;
        };
        unsafe {
            let mut hw: *mut SndPcmHwParams = std::ptr::null_mut();
            if (als.hw_malloc)(&mut hw) != 0 || hw.is_null() {
                return false;
            }
            let ok = (als.hw_any)(handle.ptr, hw) == 0
                && (als.hw_access)(handle.ptr, hw, SND_PCM_ACCESS_RW_INTERLEAVED) == 0
                && (als.hw_format)(handle.ptr, hw, SND_PCM_FORMAT_S16_LE) == 0
                && (als.hw_rate)(handle.ptr, hw, rate, 0) == 0
                && (als.hw_channels)(handle.ptr, hw, channels) == 0
                && (als.hw)(handle.ptr, hw) == 0;
            (als.hw_free)(hw);
            ok
        }
    }

    pub fn write_interleaved(handle: &PcmHandle, buf: &[i16], channels: u32) -> bool {
        if channels == 0 {
            return false;
        }
        let Some(als) = library() else {
            return false;
        };
        let frames = buf.len() as u64 / channels as u64;
        unsafe { (als.writei)(handle.ptr, buf.as_ptr().cast(), frames) >= 0 }
    }

    pub fn prepare(handle: &PcmHandle) {
        if let Some(als) = library() {
            unsafe {
                let _ = (als.prepare)(handle.ptr);
            }
        }
    }
}

fn scale_sample(s: i16, volume: f32) -> i16 {
    let v = (f32::from(s) * volume).round();
    v.clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

fn parse_wav_pcm16_mono(wav: &[u8]) -> Result<(Vec<i16>, u32), &'static str> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("bad wav");
    }
    let mut rate = 0u32;
    let mut bits = 0u16;
    let mut channels = 0u16;
    let mut data_off = None;
    let mut data_len = 0usize;
    let mut pos = 12usize;
    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let sz = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        if pos + sz > wav.len() {
            break;
        }
        if id == b"fmt " && sz >= 16 {
            channels = u16::from_le_bytes(wav[pos + 2..pos + 4].try_into().unwrap());
            rate = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap());
            bits = u16::from_le_bytes(wav[pos + 14..pos + 16].try_into().unwrap());
        } else if id == b"data" {
            data_off = Some(pos);
            data_len = sz;
        }
        pos += sz + (sz & 1);
    }
    if channels != 1 || bits != 16 || rate == 0 {
        return Err("unsupported wav");
    }
    let off = data_off.ok_or("no data chunk")?;
    if off + data_len > wav.len() {
        return Err("truncated data");
    }
    let mut out = Vec::with_capacity(data_len / 2);
    let bytes = &wav[off..off + data_len];
    for chunk in bytes.chunks_exact(2) {
        out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    Ok((out, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_wav_parses() {
        let (s, rate) = parse_wav_pcm16_mono(PURR_WAV).unwrap();
        assert!(rate >= 8_000);
        assert!(!s.is_empty());
    }

    #[test]
    fn volume_scales() {
        assert_eq!(scale_sample(1000, 0.5), 500);
        assert_eq!(scale_sample(1000, 0.0), 0);
    }

    #[test]
    fn parse_asound_cards_typical() {
        let text = "\
 0 [SB             ]: HDA-Intel - HDA ATI SB
                      HDA ATI SB at 0xfe024000 irq 16
 1 [NVidia         ]: HDA-Intel - HDA NVidia
                      HDA NVidia at 0xfcffc000 irq 19
 2 [headset        ]: USB-Audio - Sennheiser USB headset
                      Sennheiser Communications Sennheiser USB headset at usb-0000:00:12.0-1, full sp
";
        let indices = parse_asound_card_indices(text);
        assert_eq!(indices, vec![0, 1, 2]);
        assert!(!indices.contains(&3));
    }

    #[test]
    fn parse_asound_cards_empty_and_broken() {
        assert!(parse_asound_card_indices("").is_empty());
        assert!(parse_asound_card_indices("not a card file\nirq 16\n").is_empty());
    }
}
