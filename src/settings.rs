use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub work: u32,
    #[serde(rename = "break", default)]
    pub break_min: u32,
    #[serde(default)]
    pub long_break: u32,
    #[serde(default)]
    pub cycles: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            work: 30,
            break_min: 5,
            long_break: 20,
            cycles: 4,
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("FocusLock").join("settings.json"))
}

pub fn parse_settings_str(raw: &str) -> Settings {
    let mut cfg = Settings::default();
    // PowerShell 5.1 writes a UTF-8 BOM when saving settings.json; strip it so both versions share the file cleanly.
    let clean = raw.trim_start_matches('\u{feff}');
    if let Ok(parsed) = serde_json::from_str::<Settings>(clean) {
        if parsed.work > 0 {
            cfg.work = parsed.work;
        }
        if parsed.break_min > 0 {
            cfg.break_min = parsed.break_min;
        }
        if parsed.long_break > 0 {
            cfg.long_break = parsed.long_break;
        }
        if parsed.cycles > 0 {
            cfg.cycles = parsed.cycles;
        }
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
    use super::parse_settings_str;

    #[test]
    fn parses_utf8_bom_from_powershell() {
        let bom_json = "\u{feff}{\n  \"work\": 45,\n  \"break\": 10,\n  \"longBreak\": 25,\n  \"cycles\": 3\n}";
        let s = parse_settings_str(bom_json);
        assert_eq!(s.work, 45);
        assert_eq!(s.break_min, 10);
        assert_eq!(s.long_break, 25);
        assert_eq!(s.cycles, 3);
    }
}
