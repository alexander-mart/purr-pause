//! EDN-LD configuration loading and defaults.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Break-timing and audio settings from `config.edn`.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub small_every: u64,
    pub small_for: u64,
    pub big_after: u64,
    pub big_for: u64,
    pub max_ignore: u64,
    pub purr_enabled: bool,
    pub purr_volume: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            small_every: 1200,
            small_for: 20,
            big_after: 3,
            big_for: 60,
            max_ignore: 300,
            purr_enabled: true,
            purr_volume: 0.4,
        }
    }
}

/// Configuration load failure (process must not start).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Read { path: PathBuf, message: String },
    Parse {
        path: PathBuf,
        key: String,
        message: String,
    },
    MissingContext { path: PathBuf },
    InvalidValue { path: PathBuf, key: &'static str },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Read { path, message } => write!(f, "{}: {}", path.display(), message),
            ConfigError::Parse { path, key, message } => {
                write!(f, "{}: {}: {}", path.display(), key, message)
            }
            ConfigError::MissingContext { path } => write!(f, "{}: :context", path.display()),
            ConfigError::InvalidValue { path, key } => write!(f, "{}: {}", path.display(), key),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Resolved path for `config.edn` (may not exist).
pub fn config_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("purr-pause/config.edn");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| String::from("/"));
    PathBuf::from(home).join(".config/purr-pause/config.edn")
}

/// Load config from the standard path; missing file uses [`Config::default`].
pub fn load() -> Result<Config, ConfigError> {
    let path = config_path();
    load_from_path(&path)
}

/// Load from a specific path; missing file uses defaults.
pub fn load_from_path(path: &Path) -> Result<Config, ConfigError> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let content = fs::read_to_string(path).map_err(|e| ConfigError::Read {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    parse_config_file(path, &content)
}

/// Parse EDN content as if it were stored at `path` (for tests).
pub fn parse_config_file(path: &Path, content: &str) -> Result<Config, ConfigError> {
    let root = edn::parse(content).map_err(|message| {
        let (key, message) = split_keyed_error(message);
        ConfigError::Parse {
            path: path.to_path_buf(),
            key,
            message,
        }
    })?;
    let map = root.as_map().ok_or_else(|| ConfigError::Parse {
        path: path.to_path_buf(),
        key: String::from("config"),
        message: String::from("top-level value must be a map"),
    })?;

    let context_val = map_get(map, "context").ok_or_else(|| ConfigError::MissingContext {
        path: path.to_path_buf(),
    })?;
    validate_context(context_val, path)?;

    let path_buf = path.to_path_buf();
    let mut cfg = Config::default();
    apply_u64(map, "small-every", &path_buf, &mut cfg.small_every)?;
    apply_u64(map, "small-for", &path_buf, &mut cfg.small_for)?;
    apply_u64(map, "big-after", &path_buf, &mut cfg.big_after)?;
    apply_u64(map, "big-for", &path_buf, &mut cfg.big_for)?;
    apply_u64(map, "max-ignore", &path_buf, &mut cfg.max_ignore)?;
    apply_bool(map, "purr-enabled", &path_buf, &mut cfg.purr_enabled)?;
    apply_f64(map, "purr-volume", &path_buf, &mut cfg.purr_volume)?;

    Ok(cfg)
}

fn apply_u64(
    map: &[(edn::Value, edn::Value)],
    key: &'static str,
    path: &PathBuf,
    field: &mut u64,
) -> Result<(), ConfigError> {
    if let Some(v) = map_get(map, key) {
        *field = parse_u64(v).map_err(|_| ConfigError::InvalidValue {
            path: path.clone(),
            key,
        })?;
    }
    Ok(())
}

fn apply_bool(
    map: &[(edn::Value, edn::Value)],
    key: &'static str,
    path: &PathBuf,
    field: &mut bool,
) -> Result<(), ConfigError> {
    if let Some(v) = map_get(map, key) {
        *field = parse_bool(v).map_err(|_| ConfigError::InvalidValue {
            path: path.clone(),
            key,
        })?;
    }
    Ok(())
}

fn apply_f64(
    map: &[(edn::Value, edn::Value)],
    key: &'static str,
    path: &PathBuf,
    field: &mut f64,
) -> Result<(), ConfigError> {
    if let Some(v) = map_get(map, key) {
        *field = parse_f64(v).map_err(|_| ConfigError::InvalidValue {
            path: path.clone(),
            key,
        })?;
    }
    Ok(())
}

fn split_keyed_error(message: String) -> (String, String) {
    if let Some((key, rest)) = message.split_once(": ") {
        if key == "config" || key.starts_with(':') {
            return (key.to_string(), rest.to_string());
        }
    }
    (String::from("config"), message)
}

fn map_get<'a>(map: &'a [(edn::Value, edn::Value)], key: &str) -> Option<&'a edn::Value> {
    map.iter()
        .find(|(k, _)| keyword_name(k) == Some(key))
        .map(|(_, v)| v)
}

fn keyword_name(v: &edn::Value) -> Option<&str> {
    match v {
        edn::Value::Keyword(k) => Some(k.as_str()),
        _ => None,
    }
}

fn parse_u64(v: &edn::Value) -> Result<u64, &'static str> {
    if let Some(n) = literal_as_u64(v) {
        return n.map_err(|_| "type");
    }
    match v {
        edn::Value::Int(n) if *n >= 0 => Ok(*n as u64),
        _ => Err("type"),
    }
}

fn parse_bool(v: &edn::Value) -> Result<bool, &'static str> {
    if let Some(b) = literal_as_bool(v) {
        return b.map_err(|_| "type");
    }
    match v {
        edn::Value::Bool(b) => Ok(*b),
        _ => Err("type"),
    }
}

fn parse_f64(v: &edn::Value) -> Result<f64, &'static str> {
    if let Some(n) = literal_as_f64(v) {
        return n.map_err(|_| "type");
    }
    match v {
        edn::Value::Int(n) => Ok(*n as f64),
        edn::Value::Float(n) => Ok(*n),
        _ => Err("type"),
    }
}

fn literal_as_u64(v: &edn::Value) -> Option<Result<u64, ()>> {
    let map = v.as_map()?;
    let value = map_get(map, "value")?;
    let ty = map_get(map, "type")?;
    if !type_is_xsd(ty, "integer") {
        return Some(Err(()));
    }
    Some(parse_literal_integer(value))
}

fn literal_as_bool(v: &edn::Value) -> Option<Result<bool, ()>> {
    let map = v.as_map()?;
    let value = map_get(map, "value")?;
    let ty = map_get(map, "type")?;
    if !type_is_xsd(ty, "boolean") {
        return Some(Err(()));
    }
    match value {
        edn::Value::Bool(b) => Some(Ok(*b)),
        edn::Value::String(s) if s == "true" => Some(Ok(true)),
        edn::Value::String(s) if s == "false" => Some(Ok(false)),
        _ => Some(Err(())),
    }
}

fn literal_as_f64(v: &edn::Value) -> Option<Result<f64, ()>> {
    let map = v.as_map()?;
    let value = map_get(map, "value")?;
    let ty = map_get(map, "type")?;
    if !(type_is_xsd(ty, "decimal") || type_is_xsd(ty, "double")) {
        return Some(Err(()));
    }
    Some(parse_literal_decimal(value))
}

fn parse_literal_integer(v: &edn::Value) -> Result<u64, ()> {
    match v {
        edn::Value::Int(n) if *n >= 0 => Ok(*n as u64),
        edn::Value::String(s) => s.parse::<u64>().map_err(|_| ()),
        _ => Err(()),
    }
}

fn parse_literal_decimal(v: &edn::Value) -> Result<f64, ()> {
    match v {
        edn::Value::Int(n) => Ok(*n as f64),
        edn::Value::Float(n) => Ok(*n),
        edn::Value::String(s) => s.parse::<f64>().map_err(|_| ()),
        _ => Err(()),
    }
}

fn type_is_xsd(ty: &edn::Value, local: &str) -> bool {
    const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
    match ty {
        edn::Value::Keyword(k) => k.as_str() == &format!("xsd:{local}"),
        edn::Value::String(s) => s == &format!("{XSD}{local}"),
        _ => false,
    }
}

const CONTEXT_KEY: &str = "context";

fn validate_context(ctx: &edn::Value, path: &Path) -> Result<(), ConfigError> {
    let path_buf = path.to_path_buf();
    let ctx_map = ctx.as_map().ok_or_else(|| ConfigError::InvalidValue {
        path: path_buf.clone(),
        key: CONTEXT_KEY,
    })?;
    let nil_default = ctx_map
        .iter()
        .find(|(k, _)| matches!(k, edn::Value::Nil))
        .map(|(_, v)| v)
        .ok_or_else(|| ConfigError::InvalidValue {
            path: path_buf.clone(),
            key: CONTEXT_KEY,
        })?;
    if keyword_name(nil_default) != Some("pp") {
        return Err(ConfigError::InvalidValue {
            path: path_buf.clone(),
            key: CONTEXT_KEY,
        });
    }
    let pp = map_get(ctx_map, "pp").ok_or_else(|| ConfigError::InvalidValue {
        path: path_buf.clone(),
        key: CONTEXT_KEY,
    })?;
    match pp {
        edn::Value::String(s) if s == "urn:purr-pause:config:" => Ok(()),
        _ => Err(ConfigError::InvalidValue {
            path: path_buf,
            key: CONTEXT_KEY,
        }),
    }
}

// --- minimal EDN reader (maps, keywords, scalars) ---

mod edn {
    use std::iter::Peekable;
    use std::str::Chars;

    #[derive(Debug, Clone, PartialEq)]
    pub enum Value {
        Nil,
        Bool(bool),
        Int(i64),
        Float(f64),
        String(String),
        Keyword(Keyword),
        Map(Vec<(Value, Value)>),
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Keyword(String);

    impl Keyword {
        pub fn as_str(&self) -> &str {
            &self.0
        }
    }

    impl Value {
        pub fn as_map(&self) -> Option<&[(Value, Value)]> {
            match self {
                Value::Map(m) => Some(m),
                _ => None,
            }
        }
    }

    fn prefix_keyed(key: &str, err: String) -> String {
        if let Some((head, _)) = err.split_once(": ") {
            if head == "config" || head.starts_with(':') {
                return err;
            }
        }
        format!("{key}: {err}")
    }

    fn edn_key_label(value: &Value) -> String {
        match value {
            Value::Keyword(k) => format!(":{}", k.0),
            Value::String(s) => format!(":{s}"),
            _ => String::from("config"),
        }
    }

    pub fn parse(input: &str) -> Result<Value, String> {
        let mut p = Parser::new(input);
        let v = p.read_value()?;
        p.skip_trivia();
        if p.peek().is_some() {
            return Err(String::from("trailing input after value"));
        }
        Ok(v)
    }

    struct Parser<'a> {
        chars: Peekable<Chars<'a>>,
    }

    impl<'a> Parser<'a> {
        fn new(input: &'a str) -> Self {
            Self {
                chars: input.chars().peekable(),
            }
        }

        fn peek(&mut self) -> Option<char> {
            self.chars.peek().copied()
        }

        fn next(&mut self) -> Option<char> {
            self.chars.next()
        }

        fn skip_trivia(&mut self) {
            while let Some(c) = self.peek() {
                if c.is_whitespace() || c == ',' {
                    self.next();
                } else if c == ';' {
                    self.next();
                    while let Some(ch) = self.next() {
                        if ch == '\n' {
                            break;
                        }
                    }
                } else {
                    break;
                }
            }
        }

        fn read_value(&mut self) -> Result<Value, String> {
            self.skip_trivia();
            let c = self.peek().ok_or_else(|| String::from("unexpected end of input"))?;
            match c {
                '{' => self.read_map(),
                '"' => self.read_string(),
                ':' => Ok(Value::Keyword(self.read_keyword()?)),
                '-' | '0'..='9' => self.read_number(),
                _ if c.is_alphabetic() => self.read_token(),
                _ => Err(format!("unexpected character {:?}", c)),
            }
        }

        fn read_map(&mut self) -> Result<Value, String> {
            self.next(); // {
            let mut pairs = Vec::new();
            loop {
                self.skip_trivia();
                if self.peek() == Some('}') {
                    self.next();
                    break;
                }
                let key = self
                    .read_value()
                    .map_err(|e| prefix_keyed("config", e))?;
                let key_name = edn_key_label(&key);
                let val = self
                    .read_value()
                    .map_err(|e| prefix_keyed(&key_name, e))?;
                pairs.push((key, val));
            }
            Ok(Value::Map(pairs))
        }

        fn read_keyword(&mut self) -> Result<Keyword, String> {
            self.next(); // :
            let mut s = String::new();
            while let Some(c) = self.peek() {
                if c.is_whitespace() || c == ',' || matches!(c, '{' | '}' | '[' | ']' | '"' | ';')
                {
                    break;
                }
                s.push(c);
                self.next();
            }
            if s.is_empty() {
                return Err(String::from("empty keyword"));
            }
            Ok(Keyword(s))
        }

        fn read_string(&mut self) -> Result<Value, String> {
            self.next(); // "
            let mut s = String::new();
            while let Some(c) = self.next() {
                match c {
                    '"' => return Ok(Value::String(s)),
                    '\\' => {
                        let esc = self.next().ok_or_else(|| String::from("unfinished string"))?;
                        match esc {
                            '"' => s.push('"'),
                            '\\' => s.push('\\'),
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            other => s.push(other),
                        }
                    }
                    other => s.push(other),
                }
            }
            Err(String::from("unfinished string"))
        }

        fn read_number(&mut self) -> Result<Value, String> {
            let mut negative = false;
            if self.peek() == Some('-') {
                negative = true;
                self.next();
            }
            let mut int_part = String::new();
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    int_part.push(c);
                    self.next();
                } else {
                    break;
                }
            }
            if int_part.is_empty() {
                return Err(String::from("invalid number"));
            }
            if self.peek() == Some('.') {
                self.next();
                let mut frac = String::new();
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        frac.push(c);
                        self.next();
                    } else {
                        break;
                    }
                }
                let mut num = format!("{int_part}.{frac}");
                if negative {
                    num.insert(0, '-');
                }
                let f: f64 = num
                    .parse()
                    .map_err(|_| String::from("invalid float literal"))?;
                return Ok(Value::Float(f));
            }
            let mut num = int_part;
            if negative {
                num.insert(0, '-');
            }
            let n: i64 = num
                .parse()
                .map_err(|_| String::from("integer out of range"))?;
            Ok(Value::Int(n))
        }

        fn read_token(&mut self) -> Result<Value, String> {
            let mut s = String::new();
            while let Some(c) = self.peek() {
                if c.is_whitespace() || c == ',' || matches!(c, '{' | '}' | '[' | ']' | '"' | ';')
                {
                    break;
                }
                s.push(c);
                self.next();
            }
            match s.as_str() {
                "nil" => Ok(Value::Nil),
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                other => Err(format!("unknown token {:?}", other)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const DESCRIBED_CONTEXT: &str = r#"
{:context {nil :pp
           :pp "urn:purr-pause:config:"
           :xsd "http://www.w3.org/2001/XMLSchema#"
           :rdfs "http://www.w3.org/2000/01/rdf-schema#"
           :small-every {:id :pp:small-every
                         :type :xsd:integer
                         :rdfs:comment "Секунд работы до малого перерыва."}
           :small-for {:id :pp:small-for
                       :type :xsd:integer
                       :rdfs:comment "Длительность малого перерыва в секундах."}
           :big-after {:id :pp:big-after
                       :type :xsd:integer
                       :rdfs:comment "Число малых перерывов до большого."}
           :big-for {:id :pp:big-for
                     :type :xsd:integer
                     :rdfs:comment "Длительность большого перерыва в секундах."}
           :max-ignore {:id :pp:max-ignore
                        :type :xsd:integer
                        :rdfs:comment "Секунд игнорирования фазы 1 до перехода на полный экран."}
           :purr-enabled {:id :pp:purr-enabled
                          :type :xsd:boolean
                          :rdfs:comment "Включить мурчание во второй фазе перерыва."}
           :purr-volume {:id :pp:purr-volume
                         :type :xsd:decimal
                         :rdfs:comment "Громкость мурчания от 0.0 до 1.0."}}"#;

    const SAMPLE: &str = r#"
{:context {nil :pp
           :pp "urn:purr-pause:config:"
           :xsd "http://www.w3.org/2001/XMLSchema#"
           :rdfs "http://www.w3.org/2000/01/rdf-schema#"
           :small-every {:id :pp:small-every
                         :type :xsd:integer
                         :rdfs:comment "Секунд работы до малого перерыва."}
           :small-for {:id :pp:small-for
                       :type :xsd:integer
                       :rdfs:comment "Длительность малого перерыва в секундах."}
           :big-after {:id :pp:big-after
                       :type :xsd:integer
                       :rdfs:comment "Число малых перерывов до большого."}
           :big-for {:id :pp:big-for
                     :type :xsd:integer
                     :rdfs:comment "Длительность большого перерыва в секундах."}
           :max-ignore {:id :pp:max-ignore
                        :type :xsd:integer
                        :rdfs:comment "Секунд игнорирования фазы 1 до перехода на полный экран."}
           :purr-enabled {:id :pp:purr-enabled
                          :type :xsd:boolean
                          :rdfs:comment "Включить мурчание во второй фазе перерыва."}
           :purr-volume {:id :pp:purr-volume
                         :type :xsd:decimal
                         :rdfs:comment "Громкость мурчания от 0.0 до 1.0."}}
 :small-every 1200
 :small-for 20
 :big-after 3
 :big-for 60
 :max-ignore 300
 :purr-enabled true
 :purr-volume 0.4}
"#;

    fn path() -> &'static Path {
        Path::new("/tmp/purr-pause-test-config.edn")
    }

    #[test]
    fn described_context_loads() {
        let edn = format!(
            "{DESCRIBED_CONTEXT}
 :small-every 1
 :small-for 20
 :big-after 3
 :big-for 60
 :max-ignore 300
 :purr-enabled true
 :purr-volume 0.4}}"
        );
        let cfg = parse_config_file(path(), &edn).expect("described context");
        assert_eq!(cfg.small_every, 1);
        assert_eq!(cfg, Config {
            small_every: 1,
            ..Config::default()
        });
    }

    #[test]
    fn spec_section_4_sample() {
        let cfg = parse_config_file(path(), SAMPLE).expect("sample config");
        assert_eq!(cfg.small_every, 1200);
        assert_eq!(cfg.small_for, 20);
        assert_eq!(cfg.big_after, 3);
        assert_eq!(cfg.big_for, 60);
        assert_eq!(cfg.max_ignore, 300);
        assert!(cfg.purr_enabled);
        assert!((cfg.purr_volume - 0.4).abs() < f64::EPSILON);
    }

    #[test]
    fn full_literal_small_for() {
        let edn = r#"
{:context {nil :pp :pp "urn:purr-pause:config:"}
 :small-for {:value "20" :type :xsd:integer}}
"#;
        let cfg = parse_config_file(path(), edn).unwrap();
        assert_eq!(cfg.small_for, 20);
        assert_eq!(cfg.small_every, 1200);
    }

    #[test]
    fn defaults_when_keys_omitted_with_context() {
        let edn = r#"{:context {nil :pp :pp "urn:purr-pause:config:"}}"#;
        let cfg = parse_config_file(path(), edn).unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn missing_file_uses_defaults() {
        let missing = Path::new("/nonexistent/purr-pause/config.edn");
        let cfg = load_from_path(missing).unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn unknown_keys_ignored() {
        let edn = r#"
{:context {nil :pp :pp "urn:purr-pause:config:"}
 :unknown-setting 999
 :small-for 42}
"#;
        let cfg = parse_config_file(path(), edn).unwrap();
        assert_eq!(cfg.small_for, 42);
        assert_eq!(cfg.small_every, 1200);
    }

    #[test]
    fn missing_context_fails() {
        let edn = "{:small-every 100}";
        let err = parse_config_file(path(), edn).unwrap_err();
        assert_eq!(
            err,
            ConfigError::MissingContext {
                path: path().to_path_buf()
            }
        );
    }

    #[test]
    fn broken_file_fails() {
        let err = parse_config_file(path(), "{:context").unwrap_err();
        match err {
            ConfigError::Parse { path: p, key, message } => {
                assert_eq!(p, path().to_path_buf());
                assert_eq!(key, ":context");
                assert!(!message.is_empty());
                let text = ConfigError::Parse {
                    path: p,
                    key,
                    message,
                }
                .to_string();
                assert!(text.contains(&path().display().to_string()));
                assert!(text.contains(":context"));
            }
            other => panic!("expected parse error, got {other:?}"),
        }
    }

    #[test]
    fn invalid_context_value_fails() {
        let edn = "{:context false :small-every 1}";
        let err = parse_config_file(path(), edn).unwrap_err();
        assert!(matches!(err, ConfigError::InvalidValue { key: "context", .. }));
    }

    #[test]
    fn non_xsd_literal_type_fails() {
        let edn = r#"
{:context {nil :pp :pp "urn:purr-pause:config:"}
 :small-every {:value "10" :type :integer}}
"#;
        let err = parse_config_file(path(), edn).unwrap_err();
        assert!(matches!(err, ConfigError::InvalidValue { key: "small-every", .. }));
    }

    #[test]
    fn wrong_type_fails_with_key() {
        let edn = r#"
{:context {nil :pp :pp "urn:purr-pause:config:"}
 :small-every "not-a-number"}
"#;
        let err = parse_config_file(path(), edn).unwrap_err();
        assert!(matches!(err, ConfigError::InvalidValue { key: "small-every", .. }));
    }
}