//! purr-pause — lightweight native Linux break reminder.

use purr_pause::{audio, config, control, present, rhythm};

fn main() {
    let cfg = match config::load() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    if let Err(err) = control::install() {
        eprintln!("control: {err}");
        std::process::exit(1);
    }
    let mut rhythm = rhythm::Rhythm::from_config(&cfg);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    rhythm.record_activity(now);
    rhythm.tick(now);
    audio::install(audio::PurrPlayer::new(&cfg));
    if let Err(err) = present::run(&mut rhythm) {
        eprintln!("present: {err}");
        std::process::exit(1);
    }
}