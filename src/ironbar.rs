//! Ironbar configuration — flat single-bar JSON model.
//!
//! Unlike waybar's named-panels layout, ironbar uses one flat config:
//!
//! ```json
//! {
//!   "position": "top",
//!   "height": 26,
//!   "output": "*",
//!   "modules-left": ["workspaces", "window"],
//!   "modules-center": ["clock"],
//!   "modules-right": ["cpu", "memory", "tray"],
//!   "widget": { "clock": { "format": "%H:%M" } }
//! }
//! ```
//!
//! Module entries may be plain strings (`"clock"`) or objects
//! (`{"name": "clock", "format": "%H:%M"}`) — both normalize to
//! `(name, inline-config)` pairs.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Errors for ironbar config operations.
#[derive(Debug)]
pub enum IronbarError {
    Io(std::io::Error),
    Json(serde_json::Error),
    /// Module entry has no resolvable name
    BadModule(Value),
    /// Unknown position value
    BadPosition(String),
}

impl std::fmt::Display for IronbarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "i/o: {e}"),
            Self::Json(e) => write!(f, "json: {e}"),
            Self::BadModule(v) => write!(f, "module entry has no name: {v}"),
            Self::BadPosition(p) => write!(f, "unknown position '{p}'"),
        }
    }
}

impl std::error::Error for IronbarError {}

impl From<std::io::Error> for IronbarError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for IronbarError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

/// Bar edge position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl Position {
    /// Parse a position string.
    pub fn parse(s: &str) -> Result<Self, IronbarError> {
        match s.to_ascii_lowercase().as_str() {
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            other => Err(IronbarError::BadPosition(other.to_string())),
        }
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        })
    }
}

/// A module entry normalized from string or object form.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    /// Widget/module name (e.g. "clock", "cpu", "custom/foo").
    pub name: String,
    /// Inline config (empty object for plain-string entries).
    pub config: BTreeMap<String, Value>,
}

/// Deserialize a module entry: `"name"` or `{"name": "x", ...}`.
impl<'de> Deserialize<'de> for Module {
    fn deserialize<D>(d: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let v = Value::deserialize(d)?;
        match v {
            Value::String(name) => Ok(Module {
                name,
                config: BTreeMap::new(),
            }),
            Value::Object(mut map) => {
                let name = map
                    .remove("name")
                    .and_then(|n| n.as_str().map(str::to_string))
                    .ok_or_else(|| serde::de::Error::custom("module object missing 'name'"))?;
                Ok(Module {
                    name,
                    config: map.into_iter().collect(),
                })
            }
            other => Err(serde::de::Error::custom(format!(
                "bad module entry: {other}"
            ))),
        }
    }
}

impl Serialize for Module {
    fn serialize<S>(&self, s: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if self.config.is_empty() {
            s.serialize_str(&self.name)
        } else {
            let mut m = serde_json::Map::new();
            m.insert("name".into(), Value::String(self.name.clone()));
            for (k, v) in &self.config {
                m.insert(k.clone(), v.clone());
            }
            Value::Object(m).serialize(s)
        }
    }
}

/// Flat ironbar config.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IronbarConfig {
    /// Output glob ("*" default = all outputs).
    #[serde(default)]
    pub output: String,
    /// Bar position.
    #[serde(default = "default_position")]
    pub position: Position,
    /// Bar thickness px.
    #[serde(default = "default_height")]
    pub height: u32,
    /// Whether the bar is shown.
    #[serde(default = "default_true")]
    pub visible: bool,
    /// Whether to hide when a window is fullscreen.
    #[serde(default = "default_true")]
    pub hide_empty: bool,
    #[serde(default, rename = "modules-left")]
    pub modules_left: Vec<Module>,
    #[serde(default, rename = "modules-center")]
    pub modules_center: Vec<Module>,
    #[serde(default, rename = "modules-right")]
    pub modules_right: Vec<Module>,
    /// Per-widget config keyed by widget name.
    #[serde(default)]
    pub widget: BTreeMap<String, Value>,
    /// Arbitrary extra keys.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn default_position() -> Position {
    Position::Top
}
fn default_height() -> u32 {
    26
}
fn default_true() -> bool {
    true
}

impl IronbarConfig {
    /// Parse config JSON text.
    pub fn parse(text: &str) -> Result<Self, IronbarError> {
        Ok(serde_json::from_str(text)?)
    }

    /// Load from file.
    pub fn load(path: &Path) -> Result<Self, IronbarError> {
        let text = std::fs::read_to_string(path)?;
        Self::parse(&text)
    }

    /// Serialize to pretty JSON.
    pub fn to_json(&self) -> Result<String, IronbarError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// All modules in layout order.
    pub fn modules(&self) -> impl Iterator<Item = &Module> {
        self.modules_left
            .iter()
            .chain(&self.modules_center)
            .chain(&self.modules_right)
    }

    /// Module names in layout order.
    pub fn module_names(&self) -> Vec<&str> {
        self.modules().map(|m| m.name.as_str()).collect()
    }

    /// Total module count.
    pub fn module_count(&self) -> usize {
        self.modules_left.len() + self.modules_center.len() + self.modules_right.len()
    }

    /// Effective config for a widget: inline module config merged over
    /// the `widget` table (inline wins).
    pub fn widget_config(&self, name: &str) -> Value {
        let mut merged = self.widget.get(name).cloned().unwrap_or(Value::Null);
        for m in self.modules() {
            if m.name == name && !m.config.is_empty() {
                if merged.is_null() {
                    merged = Value::Object(serde_json::Map::new());
                }
                if let (Value::Object(dst), Value::Object(src)) = (
                    &mut merged,
                    Value::Object(
                        m.config
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                    ),
                ) {
                    for (k, v) in src {
                        dst.insert(k, v);
                    }
                }
            }
        }
        merged
    }

    /// Default config path candidates.
    pub fn default_paths() -> Vec<PathBuf> {
        let mut v = Vec::new();
        if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
            let xdg = PathBuf::from(x);
            v.push(xdg.join("ironbar/config.json"));
        }
        if let Ok(h) = std::env::var("HOME") {
            let home = PathBuf::from(h);
            v.push(home.join(".config/ironbar/config.json"));
        }
        v.push(PathBuf::from("/etc/xdg/ironbar/config.json"));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "position": "bottom",
        "height": 30,
        "modules-left": ["workspaces", {"name": "clock", "format": "%H:%M"}],
        "modules-center": [],
        "modules-right": ["cpu", "memory", "tray"],
        "widget": {"clock": {"format": "%H:%M", "tooltip": false}}
    }"#;

    #[test]
    fn parses_flat_config() {
        let cfg = IronbarConfig::parse(SAMPLE).unwrap();
        assert_eq!(cfg.position, Position::Bottom);
        assert_eq!(cfg.height, 30);
        assert_eq!(cfg.modules_left.len(), 2);
        // object form module keeps inline config
        let clock = &cfg.modules_left[1];
        assert_eq!(clock.name, "clock");
        assert_eq!(clock.config.get("format").unwrap(), "%H:%M");
        // string form has empty config
        assert!(cfg.modules_left[0].config.is_empty());
    }

    #[test]
    fn widget_config_merges() {
        let cfg = IronbarConfig::parse(SAMPLE).unwrap();
        let wc = cfg.widget_config("clock");
        // widget table has format+tooltip; inline adds nothing new
        assert_eq!(wc["format"], "%H:%M");
        assert_eq!(wc["tooltip"], false);
        // unknown widget -> null
        assert!(cfg.widget_config("nonexistent").is_null());
    }

    #[test]
    fn roundtrip_preserves_forms() {
        let cfg = IronbarConfig::parse(SAMPLE).unwrap();
        let text = cfg.to_json().unwrap();
        let cfg2 = IronbarConfig::parse(&text).unwrap();
        assert_eq!(cfg.module_count(), cfg2.module_count());
        assert_eq!(cfg.modules_left[1], cfg2.modules_left[1]);
    }

    #[test]
    fn bad_module_rejected() {
        assert!(IronbarConfig::parse(r#"{"modules-left":[{"no-name":1}]}"#).is_err());
        assert!(IronbarConfig::parse(r#"{"modules-left":[42]}"#).is_err());
    }
}
