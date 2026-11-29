//! Deferrals (Unix socket + signal) and phase-2 dismiss via input (see [`crate::rhythm::Rhythm::record_activity`]).

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use libc::{c_int, sighandler_t, SIGUSR1};

use crate::rhythm::Rhythm;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static POSTPONE_REQUESTED: AtomicBool = AtomicBool::new(false);
static LISTENER: OnceLock<Mutex<UnixListener>> = OnceLock::new();

const SOCK_NAME: &str = "purr-pause.sock";
const CMD_POSTPONE: &[u8] = b"postpone";

/// Install SIGUSR1 and the runtime control socket. Safe to call once at startup.
pub fn install() -> io::Result<()> {
    ACTIVE.store(true, Ordering::SeqCst);
    install_signal()?;
    let path = control_socket_path();
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    LISTENER
        .set(Mutex::new(listener))
        .map_err(|_| io::Error::other("control socket already installed"))?;
  Ok(())
}

/// Path to the Unix socket for external postpone commands.
pub fn control_socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        return Path::new(&runtime).join(SOCK_NAME);
    }
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/purr-pause-{uid}.sock"))
}

/// Whether [`install`] succeeded and deferral should run on each [`Rhythm::tick`].
pub(crate) fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Apply deferred postpone requests (called from [`Rhythm::tick`]).
pub(crate) fn poll_defer(rhythm: &mut Rhythm, now: u64) {
    if POSTPONE_REQUESTED.swap(false, Ordering::SeqCst) {
        rhythm.postpone_break(now);
    }

    let Some(listener) = LISTENER.get() else {
        return;
    };
    let Ok(guard) = listener.lock() else {
        return;
    };
    loop {
        match guard.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(true);
                let mut buf = [0u8; 64];
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => continue,
                    Ok(n) => {
                        let cmd = &buf[..n];
                        if cmd == CMD_POSTPONE
                            || cmd.starts_with(CMD_POSTPONE)
                            || cmd.trim_ascii().eq_ignore_ascii_case(b"postpone")
                        {
                            rhythm.postpone_break(now);
                            let _ = stream.write_all(b"ok\n");
                        } else {
                            let _ = stream.write_all(b"err unknown\n");
                        }
                    }
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }
}

/// Send `postpone` to a running instance (for scripts / tests).
pub fn send_postpone(sock_path: &Path) -> io::Result<()> {
    let mut stream = UnixStream::connect(sock_path)?;
    stream.write_all(CMD_POSTPONE)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut ack = [0u8; 16];
    let n = stream.read(&mut ack)?;
    if n >= 2 && &ack[..2] == b"ok" {
        Ok(())
    } else {
        Err(io::Error::other("postpone rejected"))
    }
}

fn install_signal() -> io::Result<()> {
    unsafe {
        if libc::signal(SIGUSR1, postpone_handler as *const () as sighandler_t) == libc::SIG_ERR {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

extern "C" fn postpone_handler(_signo: c_int) {
    POSTPONE_REQUESTED.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rhythm::{BreakPresentation, Rhythm, RhythmParams};

    fn test_rhythm() -> Rhythm {
        Rhythm::new(RhythmParams {
            small_every: 100,
            small_for: 10,
            big_after: 3,
            big_for: 30,
            max_ignore: 50,
        })
    }

    fn enter_phase1(r: &mut Rhythm) {
        r.record_activity(0);
        r.tick(0);
        for t in 1..=100 {
            r.record_activity(t);
            r.tick(t);
        }
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase1);
    }

    #[test]
    fn send_postpone_writes_command() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("test.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let client = std::thread::spawn({
            let sock = sock.clone();
            move || send_postpone(&sock)
        });
        let (mut peer, _) = listener.accept().unwrap();
        let mut buf = [0u8; 16];
        let n = peer.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], CMD_POSTPONE);
        let _ = peer.write_all(b"ok\n");
        client.join().unwrap().unwrap();
    }

    #[test]
    fn atomic_postpone_via_poll_defer() {
        let mut r = test_rhythm();
        enter_phase1(&mut r);
        POSTPONE_REQUESTED.store(true, Ordering::SeqCst);
        poll_defer(&mut r, 105);
        assert_eq!(r.snapshot().presentation, BreakPresentation::None);
    }
}