use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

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
fn default_long_break() -> u32 {
    20
}
fn default_cycles() -> u32 {
    4
}
fn default_scale() -> f64 {
    1.0
}
fn default_opacity() -> f64 {
    0.96
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_work")]
    pub work: u32,
    #[serde(rename = "break", default = "default_break")]
    pub break_min: u32,
    #[serde(default = "default_long_break")]
    pub long_break: u32,
    #[serde(default = "default_cycles")]
    pub cycles: u32,
    #[serde(default)]
    pub mode: FocusMode,
    #[serde(default)]
    pub hard_challenge: HardChallengeKind,
    #[serde(default = "default_scale")]
    pub widget_scale: f64,
    #[serde(default = "default_opacity")]
    pub widget_opacity: f64,
    #[serde(default = "default_true")]
    pub opacity_bg_only: bool,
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
            long_break: default_long_break(),
            cycles: default_cycles(),
            mode: FocusMode::Normal,
            hard_challenge: HardChallengeKind::RandomText,
            widget_scale: default_scale(),
            widget_opacity: default_opacity(),
            opacity_bg_only: true,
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
        if self.long_break == 0 {
            self.long_break = default_long_break();
        }
        if self.cycles == 0 {
            self.cycles = default_cycles();
        }
        self.widget_scale = self.widget_scale.clamp(0.75, 1.80);
        self.widget_opacity = self.widget_opacity.clamp(0.20, 1.00);
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("FocusLock").join("settings.json"))
}

pub fn parse_settings_str(raw: &str) -> Settings {
    let mut cfg = Settings::default();
    // PowerShell 5.1 writes a UTF-8 BOM when saving settings.json; strip it for seamless sharing.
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
    use super::{parse_settings_str, FocusMode, HardChallengeKind};

    #[test]
    fn parses_utf8_bom_and_defaults_new_fields() {
        let bom_json =
            "\u{feff}{\n  \"work\": 45,\n  \"break\": 10,\n  \"longBreak\": 25,\n  \"cycles\": 3\n}";
        let s = parse_settings_str(bom_json);
        assert_eq!(s.work, 45);
        assert_eq!(s.break_min, 10);
        assert_eq!(s.long_break, 25);
        assert_eq!(s.cycles, 3);
        assert_eq!(s.mode, FocusMode::Normal);
        assert_eq!(s.hard_challenge, HardChallengeKind::RandomText);
        assert!((s.widget_scale - 1.0).abs() < 1e-6);
        assert!((s.widget_opacity - 0.96).abs() < 1e-6);
        assert!(s.opacity_bg_only);
        assert!(!s.borderless);
        assert!(!s.click_through);
    }
}
