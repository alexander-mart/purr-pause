//! Command-line flags that override values from `config.edn`.

use std::fmt;

use crate::config::Config;

/// Parsed CLI overrides (unset fields leave the loaded config unchanged).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliOverrides {
    pub small_every: Option<u64>,
    pub small_for: Option<u64>,
    pub big_after: Option<u64>,
    pub big_for: Option<u64>,
    pub max_ignore: Option<u64>,
    pub purr_enabled: Option<bool>,
    pub purr_volume: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CliOutcome {
    Help,
    Run(CliOverrides),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    UnknownFlag(String),
    MissingValue { flag: String },
    InvalidValue { flag: String },
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::UnknownFlag(flag)
            | CliError::MissingValue { flag }
            | CliError::InvalidValue { flag } => write!(f, "{flag}"),
        }
    }
}

impl std::error::Error for CliError {}

/// Russian help for stdout (exit 0).
pub fn print_help() {
    println!(
        "Использование: purr-pause [ОПЦИИ]

Параметры командной строки перекрывают config.edn; файл перекрывает встроенные значения по умолчанию.

  --small-every СЕК   секунд работы до малого перерыва
  --small-for СЕК     длительность малого перерыва, секунды
  --big-after N       малых перерывов до большого
  --big-for СЕК       длительность большого перерыва, секунды
  --max-ignore СЕК    секунд игнорирования фазы 1 до полного экрана
  --purr-volume ЧИСЛО громкость мурчания 0.0–1.0
  --purr-enabled true|false  включить или выключить мурчание
  --help              показать эту справку"
    );
}

/// Parse process arguments after the program name.
pub fn parse_args<I>(mut args: I) -> Result<CliOutcome, CliError>
where
    I: Iterator<Item = String>,
{
    let mut overrides = CliOverrides::default();
    args.next(); // skip argv[0]

    while let Some(arg) = args.next() {
        if arg == "--help" {
            return Ok(CliOutcome::Help);
        }
        if !arg.starts_with("--") {
            return Err(CliError::UnknownFlag(arg));
        }
        let flag = arg.as_str();
        match flag {
            "--small-every" => {
                overrides.small_every =
                    Some(parse_u64_flag(flag, next_value(flag, &mut args)?)?);
            }
            "--small-for" => {
                overrides.small_for = Some(parse_u64_flag(flag, next_value(flag, &mut args)?)?);
            }
            "--big-after" => {
                overrides.big_after = Some(parse_u64_flag(flag, next_value(flag, &mut args)?)?);
            }
            "--big-for" => {
                overrides.big_for = Some(parse_u64_flag(flag, next_value(flag, &mut args)?)?);
            }
            "--max-ignore" => {
                overrides.max_ignore =
                    Some(parse_u64_flag(flag, next_value(flag, &mut args)?)?);
            }
            "--purr-volume" => {
                overrides.purr_volume =
                    Some(parse_volume(flag, next_value(flag, &mut args)?)?);
            }
            "--purr-enabled" => {
                overrides.purr_enabled =
                    Some(parse_bool(flag, next_value(flag, &mut args)?)?);
            }
            _ => return Err(CliError::UnknownFlag(arg)),
        }
    }

    Ok(CliOutcome::Run(overrides))
}

fn next_value(
    flag: &str,
    args: &mut impl Iterator<Item = String>,
) -> Result<String, CliError> {
    args.next().ok_or_else(|| CliError::MissingValue {
        flag: flag.to_string(),
    })
}

fn parse_u64_flag(flag: &str, raw: String) -> Result<u64, CliError> {
    if raw.starts_with('-') && raw != "-" {
        return Err(CliError::InvalidValue {
            flag: flag.to_string(),
        });
    }
    raw.parse::<u64>().map_err(|_| CliError::InvalidValue {
        flag: flag.to_string(),
    })
}

fn parse_volume(flag: &str, raw: String) -> Result<f64, CliError> {
    let v = raw.parse::<f64>().map_err(|_| CliError::InvalidValue {
        flag: flag.to_string(),
    })?;
    if !(0.0..=1.0).contains(&v) || !v.is_finite() {
        return Err(CliError::InvalidValue {
            flag: flag.to_string(),
        });
    }
    Ok(v)
}

fn parse_bool(flag: &str, raw: String) -> Result<bool, CliError> {
    match raw.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(CliError::InvalidValue {
            flag: flag.to_string(),
        }),
    }
}

/// Apply CLI overrides onto a config loaded from file or defaults.
pub fn apply_overrides(cfg: &mut Config, overrides: &CliOverrides) {
    if let Some(v) = overrides.small_every {
        cfg.small_every = v;
    }
    if let Some(v) = overrides.small_for {
        cfg.small_for = v;
    }
    if let Some(v) = overrides.big_after {
        cfg.big_after = v;
    }
    if let Some(v) = overrides.big_for {
        cfg.big_for = v;
    }
    if let Some(v) = overrides.max_ignore {
        cfg.max_ignore = v;
    }
    if let Some(v) = overrides.purr_enabled {
        cfg.purr_enabled = v;
    }
    if let Some(v) = overrides.purr_volume {
        cfg.purr_volume = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(parts: &[&str]) -> Vec<String> {
        std::iter::once(String::from("purr-pause"))
            .chain(parts.iter().map(|s| String::from(*s)))
            .collect()
    }

    fn parse(parts: &[&str]) -> Result<CliOutcome, CliError> {
        parse_args(args(parts).into_iter())
    }

    #[test]
    fn empty_argv_yields_empty_overrides() {
        let CliOutcome::Run(o) = parse(&[]).unwrap() else {
            panic!("expected run");
        };
        assert_eq!(o, CliOverrides::default());
    }

    #[test]
    fn help_flag() {
        assert_eq!(parse(&["--help"]).unwrap(), CliOutcome::Help);
    }

    #[test]
    fn all_flags_parse() {
        let CliOutcome::Run(o) = parse(&[
            "--small-every",
            "1",
            "--small-for",
            "2",
            "--big-after",
            "4",
            "--big-for",
            "5",
            "--max-ignore",
            "6",
            "--purr-volume",
            "0.5",
            "--purr-enabled",
            "false",
        ])
        .unwrap() else {
            panic!("expected run");
        };
        assert_eq!(
            o,
            CliOverrides {
                small_every: Some(1),
                small_for: Some(2),
                big_after: Some(4),
                big_for: Some(5),
                max_ignore: Some(6),
                purr_volume: Some(0.5),
                purr_enabled: Some(false),
            }
        );
    }

    #[test]
    fn apply_overrides_on_defaults() {
        let mut cfg = Config::default();
        apply_overrides(
            &mut cfg,
            &CliOverrides {
                small_for: Some(99),
                purr_enabled: Some(false),
                ..CliOverrides::default()
            },
        );
        assert_eq!(cfg.small_for, 99);
        assert!(!cfg.purr_enabled);
        assert_eq!(cfg.small_every, Config::default().small_every);
    }

    #[test]
    fn unknown_flag() {
        let err = parse(&["--nope"]).unwrap_err();
        assert_eq!(err, CliError::UnknownFlag(String::from("--nope")));
        assert_eq!(err.to_string(), "--nope");
    }

    #[test]
    fn missing_value() {
        let err = parse(&["--small-every"]).unwrap_err();
        assert_eq!(
            err,
            CliError::MissingValue {
                flag: String::from("--small-every")
            }
        );
    }

    #[test]
    fn invalid_integer() {
        let err = parse(&["--small-every", "x"]).unwrap_err();
        assert_eq!(
            err,
            CliError::InvalidValue {
                flag: String::from("--small-every")
            }
        );
    }

    #[test]
    fn invalid_volume_range() {
        let err = parse(&["--purr-volume", "1.1"]).unwrap_err();
        assert_eq!(
            err,
            CliError::InvalidValue {
                flag: String::from("--purr-volume")
            }
        );
    }

    #[test]
    fn invalid_bool() {
        let err = parse(&["--purr-enabled", "maybe"]).unwrap_err();
        assert_eq!(
            err,
            CliError::InvalidValue {
                flag: String::from("--purr-enabled")
            }
        );
    }
}