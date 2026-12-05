//! purr-pause — lightweight native Linux break reminder.

use purr_pause::{audio, cli, config, control, present, rhythm};

fn main() {
    let (cfg, overrides) = match resolve_config() {
        Ok(pair) => pair,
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
    if let Err(err) = present::run(&mut rhythm, &overrides) {
        eprintln!("present: {err}");
        std::process::exit(1);
    }
}

enum ResolveError {
    Config(config::ConfigError),
    Cli(cli::CliError),
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResolveError::Config(e) => write!(f, "{e}"),
            ResolveError::Cli(e) => write!(f, "{e}"),
        }
    }
}

fn resolve_config() -> Result<(config::Config, cli::CliOverrides), ResolveError> {
    match cli::parse_args(std::env::args()).map_err(ResolveError::Cli)? {
        cli::CliOutcome::Help => {
            cli::print_help();
            std::process::exit(0);
        }
        cli::CliOutcome::Run(overrides) => {
            let mut cfg = config::load().map_err(ResolveError::Config)?;
            cli::apply_overrides(&mut cfg, &overrides);
            Ok((cfg, overrides))
        }
    }
}