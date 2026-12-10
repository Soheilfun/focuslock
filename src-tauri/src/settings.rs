use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::siteblock::parse_blocked_sites;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FocusMode {
    Normal,
    Hard,
}

impl Default for FocusMode {
    fn default() -> Self {
        Self::Normal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardChallengeKind {
    RandomText,
    Math,
    Hold,
}

impl Default for HardChallengeKind {
    fn default() -> Self {
        Self::RandomText
    }
}

fn default_work() -> u32 {
    30
}
fn default_break() -> u32 {
    5
}
fn default_cycles() -> u32 {
    4
}

/// Valid ranges for session lengths (minutes / cycles). These are the
/// single source of truth: `validate_field` in state.rs, `sanitize()` and
/// `AppState::new` all clamp/validate against them.
pub const MIN_WORK_MIN: u32 = 1;
pub const MAX_WORK_MIN: u32 = 240;
pub const MIN_BREAK_MIN: u32 = 1;
pub const MAX_BREAK_MIN: u32 = 120;
pub const MIN_CYCLES: u32 = 1;
pub const MAX_CYCLES: u32 = 24;

fn default_scale() -> f64 {
    1.0
}
fn default_opacity() -> f64 {
    0.96
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_work")]
    pub work: u32,
    #[serde(rename = "break", default = "default_break")]
    pub break_min: u32,
    #[serde(default = "default_cycles")]
    pub cycles: u32,
    #[serde(default)]
    pub mode: FocusMode,
    #[serde(default)]
    pub hard_challenge: HardChallengeKind,
    /// Sites blocked (via the hosts file) during a Hard Mode session.
    /// Free-form list; each entry is normalized in `sanitize()`.
    /// Empty by default. At most 10 sites are kept.
    #[serde(default)]
    pub blocked_sites: Vec<String>,
    #[serde(default = "default_scale")]
    pub widget_scale: f64,
    #[serde(default = "default_opacity")]
    pub widget_opacity: f64,
    #[serde(default)]
    pub borderless: bool,
    #[serde(default)]
    pub click_through: bool,
    #[serde(default)]
    pub widget_x: Option<i32>,
    #[serde(default)]
    pub widget_y: Option<i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            work: default_work(),
            break_min: default_break(),
            cycles: default_cycles(),
            mode: FocusMode::Normal,
            hard_challenge: HardChallengeKind::RandomText,
            blocked_sites: Vec::new(),
            widget_scale: default_scale(),
            widget_opacity: default_opacity(),
            borderless: false,
            click_through: false,
            widget_x: None,
            widget_y: None,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        if self.work == 0 {
            self.work = default_work();
        }
        if self.break_min == 0 {
            self.break_min = default_break();
        }
        if self.cycles == 0 {
            self.cycles = default_cycles();
        }
        // Clamp after the 0 -> default fix above, so out-of-range values
        // from the CLI or a hand-edited settings.json can never produce
        // e.g. a 9999-minute work interval.
        self.work = self.work.clamp(MIN_WORK_MIN, MAX_WORK_MIN);
        self.break_min = self.break_min.clamp(MIN_BREAK_MIN, MAX_BREAK_MIN);
        self.cycles = self.cycles.clamp(MIN_CYCLES, MAX_CYCLES);
        self.widget_scale = self.widget_scale.clamp(0.75, 1.80);
        self.widget_opacity = self.widget_opacity.clamp(0.0, 1.00);
        // Normalize the blocked-site list (drops invalid entries,
        // deduplicates, caps at MAX_BLOCKED_SITES).
        self.blocked_sites = parse_blocked_sites(&self.blocked_sites.join(","));
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("FocusLock").join("settings.json"))
}

pub fn parse_settings_str(raw: &str) -> Settings {
    let mut cfg = Settings::default();
    let clean = raw.trim_start_matches('\u{feff}');
    if let Ok(mut parsed) = serde_json::from_str::<Settings>(clean) {
        parsed.sanitize();
        cfg = parsed;
    }
    cfg
}

pub fn load_settings() -> Settings {
    let Some(path) = settings_path() else {
        return Settings::default();
    };

    match fs::read_to_string(path) {
        Ok(raw) => parse_settings_str(&raw),
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(settings: &Settings) {
    let Some(path) = settings_path() else {
        return;
    };

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_settings_str, FocusMode, HardChallengeKind, Settings, MAX_BREAK_MIN, MAX_CYCLES,
        MAX_WORK_MIN,
    };

    #[test]
    fn parses_utf8_bom_and_defaults_new_fields() {
        let bom_json =
            "\u{feff}{\n  \"work\": 45,\n  \"break\": 10,\n  \"cycles\": 3\n}";
        let s = parse_settings_str(bom_json);
        assert_eq!(s.work, 45);
        assert_eq!(s.break_min, 10);
        assert_eq!(s.cycles, 3);
        assert_eq!(s.mode, FocusMode::Normal);
        assert_eq!(s.hard_challenge, HardChallengeKind::RandomText);
        assert!(s.blocked_sites.is_empty());
        assert!((s.widget_scale - 1.0).abs() < 1e-6);
        assert!((s.widget_opacity - 0.96).abs() < 1e-6);
        assert!(!s.borderless);
        assert!(!s.click_through);
    }

    #[test]
    fn parses_blocked_sites_and_sanitize_normalizes_them() {
        let s = parse_settings_str(
            "{\n  \"work\": 30,\n  \"blockedSites\": [\"https://www.instagram.com/\", \"youtube.com\", \"bad host\", \"instagram.com\"]\n}",
        );
        assert_eq!(s.blocked_sites, vec!["instagram.com", "youtube.com"]);

        let mut dirty = Settings {
            blocked_sites: vec![
                "  YouTube.com ".to_string(),
                "youtube.com".to_string(),
                "not a site".to_string(),
            ],
            ..Settings::default()
        };
        dirty.sanitize();
        assert_eq!(dirty.blocked_sites, vec!["youtube.com"]);
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut s = Settings {
            work: 9999,
            break_min: 999,
            cycles: 99,
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.work, MAX_WORK_MIN);
        assert_eq!(s.break_min, MAX_BREAK_MIN);
        assert_eq!(s.cycles, MAX_CYCLES);

        // Zero still falls back to the defaults, it is not clamped to 1.
        let mut zero = Settings {
            work: 0,
            break_min: 0,
            cycles: 0,
            ..Settings::default()
        };
        zero.sanitize();
        assert_eq!(zero.work, 30);
        assert_eq!(zero.break_min, 5);
        assert_eq!(zero.cycles, 4);
    }
}
