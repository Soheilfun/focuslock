use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::cli::CliArgs;
use crate::native::{primary_screen, virtual_screen};
use crate::settings::{
    load_settings, save_settings, FocusMode, HardChallengeKind, Settings,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Setup,
    Work,
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Work,
    Rest,
    LongRest,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Work => "زمان کار",
            Phase::Rest => "استراحت کوتاه",
            Phase::LongRest => "استراحت بلند",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedCommand {
    None,
    Unlock,
    OpenChallenge,
    Skip,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardChallengeSnapshot {
    pub active: bool,
    pub kind: HardChallengeKind,
    pub prompt: String,
    pub step: u32,
    pub total_steps: u32,
    pub hold_progress: f64,
    pub hold_seconds_total: u32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSnapshot {
    pub view: ViewMode,
    pub phase: Phase,
    pub phase_label: String,
    pub mode: FocusMode,
    pub hard_challenge: HardChallengeKind,
    pub cycle: u32,
    pub cycles: u32,
    pub work_min: u32,
    pub break_min: u32,
    pub long_min: u32,
    pub locked: bool,
    pub paused: bool,
    pub pre_break_warning: bool,
    pub clock_text: String,
    pub remaining_secs: u64,
    pub progress: f64,
    pub unlock_word: String,
    pub skip_word: String,
    pub widget_scale: f64,
    pub widget_opacity: f64,
    pub opacity_bg_only: bool,
    pub borderless: bool,
    pub click_through: bool,
    pub alt_held: bool,
    pub editor_open: bool,
    pub challenge: HardChallengeSnapshot,
    pub primary_center_pct_x: f64,
    pub primary_center_pct_y: f64,
}

pub fn normalize_digits(raw: &str) -> String {
    raw.chars()
        .filter_map(|c| match c {
            '0'..='9' => Some(c),
            '۰'..='۹' => char::from_u32('0' as u32 + (c as u32 - '۰' as u32)),
            '٠'..='٩' => char::from_u32('0' as u32 + (c as u32 - '٠' as u32)),
            _ => None,
        })
        .collect()
}

fn validate_field(raw: &str, min: u32, max: u32, label: &str) -> Result<u32, String> {
    let digits = normalize_digits(raw);
    let value: u32 = digits
        .parse()
        .map_err(|_| format!("مقدار «{label}» را به عدد بنویس."))?;
    if value < min || value > max {
        return Err(format!("مقدار «{label}» باید بین {min} تا {max} باشد."));
    }
    Ok(value)
}

fn next_rand(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Debug, Clone)]
pub struct ActiveChallenge {
    pub active: bool,
    pub kind: HardChallengeKind,
    pub prompt: String,
    pub expected: String,
    pub step: u32,
    pub total_steps: u32,
    pub hold_started_at: Option<Instant>,
    pub hold_required_secs: u32,
    pub error: Option<String>,
    seed: u64,
}

impl Default for ActiveChallenge {
    fn default() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(42);
        Self {
            active: false,
            kind: HardChallengeKind::RandomText,
            prompt: String::new(),
            expected: String::new(),
            step: 0,
            total_steps: 1,
            hold_started_at: None,
            hold_required_secs: 20,
            error: None,
            seed: nanos ^ 0xA5A5_5A5A_1234_5678,
        }
    }
}

impl ActiveChallenge {
    pub fn open(&mut self, kind: HardChallengeKind) {
        self.active = true;
        self.kind = kind;
        self.error = None;
        self.hold_started_at = None;
        match kind {
            HardChallengeKind::RandomText => {
                self.step = 1;
                self.total_steps = 1;
                self.generate_random_text();
            }
            HardChallengeKind::Math => {
                self.step = 1;
                self.total_steps = 4;
                self.generate_math_question();
            }
            HardChallengeKind::Hold => {
                self.step = 1;
                self.total_steps = 1;
                self.prompt = "دکمهٔ زیر را به مدت ۲۰ ثانیه بدون رها کردن نگه دار".to_string();
                self.expected.clear();
            }
        }
    }

    pub fn close(&mut self) {
        self.active = false;
        self.hold_started_at = None;
        self.error = None;
    }

    fn generate_random_text(&mut self) {
        const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";
        let mut s = String::with_capacity(40);
        for _ in 0..40 {
            let idx = (next_rand(&mut self.seed) as usize) % ALPHABET.len();
            s.push(ALPHABET[idx] as char);
        }
        self.prompt = s.clone();
        self.expected = s;
    }

    fn generate_math_question(&mut self) {
        let a = 14 + (next_rand(&mut self.seed) % 24) as i64;
        let b = 11 + (next_rand(&mut self.seed) % 18) as i64;
        let c = 12 + (next_rand(&mut self.seed) % 55) as i64;
        let add = (next_rand(&mut self.seed) % 2) == 0;
        let (expr, ans) = if add {
            (format!("{a} × {b} + {c}"), a * b + c)
        } else {
            (format!("{a} × {b} - {c}"), a * b - c)
        };
        self.prompt = expr;
        self.expected = ans.to_string();
    }

    pub fn submit_answer(&mut self, raw: &str) -> Result<bool, ()> {
        if !self.active {
            return Err(());
        }
        match self.kind {
            HardChallengeKind::RandomText => {
                if raw.trim() == self.expected {
                    self.error = None;
                    return Ok(true);
                }
                self.error = Some("متن دقیقاً مطابقت نداشت! یک کد جدید ساخته شد.".to_string());
                self.generate_random_text();
                Ok(false)
            }
            HardChallengeKind::Math => {
                let normalized = normalize_digits(raw);
                let signed = if raw.trim().starts_with('-') {
                    format!("-{normalized}")
                } else {
                    normalized
                };
                if signed == self.expected {
                    self.error = None;
                    if self.step >= self.total_steps {
                        return Ok(true);
                    }
                    self.step += 1;
                    self.generate_math_question();
                    Ok(false)
                } else {
                    self.error = Some("پاسخ اشتباه بود! چالش از مرحلهٔ ۱ ریست شد.".to_string());
                    self.step = 1;
                    self.generate_math_question();
                    Ok(false)
                }
            }
            HardChallengeKind::Hold => Ok(false),
        }
    }

    pub fn start_hold(&mut self) {
        if self.active && self.kind == HardChallengeKind::Hold {
            self.error = None;
            self.hold_started_at = Some(Instant::now());
        }
    }

    pub fn cancel_hold(&mut self) {
        if self.hold_started_at.is_some() {
            self.hold_started_at = None;
            self.error = Some("زود رها کردی! دوباره از صفر نگه دار.".to_string());
        }
    }

    pub fn hold_progress(&self) -> f64 {
        let Some(started) = self.hold_started_at else {
            return 0.0;
        };
        let secs = started.elapsed().as_secs_f64();
        (secs / f64::from(self.hold_required_secs)).clamp(0.0, 1.0)
    }

    pub fn is_hold_complete(&self) -> bool {
        self.active
            && self.kind == HardChallengeKind::Hold
            && self
                .hold_started_at
                .map(|t| t.elapsed() >= Duration::from_secs(u64::from(self.hold_required_secs)))
                .unwrap_or(false)
    }

    pub fn snapshot(&self) -> HardChallengeSnapshot {
        HardChallengeSnapshot {
            active: self.active,
            kind: self.kind,
            prompt: self.prompt.clone(),
            step: self.step,
            total_steps: self.total_steps,
            hold_progress: self.hold_progress(),
            hold_seconds_total: self.hold_required_secs,
            error: self.error.clone(),
        }
    }
}

pub struct AppState {
    pub view: ViewMode,
    pub phase: Phase,
    pub cycle: u32,
    pub locked: bool,
    pub total_secs: u64,
    pub end_at: Instant,
    pub paused: bool,
    pub paused_left: Duration,
    pub allow_close: bool,
    pub typed: String,

    pub work_min: u32,
    pub break_min: u32,
    pub long_min: u32,
    pub cycles: u32,
    pub mode: FocusMode,
    pub hard_challenge: HardChallengeKind,

    pub widget_scale: f64,
    pub widget_opacity: f64,
    pub opacity_bg_only: bool,
    pub borderless: bool,
    pub click_through: bool,
    pub widget_x: Option<i32>,
    pub widget_y: Option<i32>,

    pub alt_held: bool,
    pub editor_open: bool,
    pub challenge: ActiveChallenge,

    pub unlock_word: String,
    pub skip_word: String,
}

impl AppState {
    pub fn new(cli: CliArgs) -> Self {
        let saved = load_settings();
        let work_min = if cli.work > 0 { cli.work } else { saved.work };
        let break_min = if cli.break_min > 0 { cli.break_min } else { saved.break_min };
        let long_min = if cli.long_break > 0 { cli.long_break } else { saved.long_break };
        let cycles = if cli.cycles > 0 { cli.cycles } else { saved.cycles };

        Self {
            view: ViewMode::Setup,
            phase: Phase::Work,
            cycle: 1,
            locked: false,
            total_secs: 0,
            end_at: Instant::now(),
            paused: false,
            paused_left: Duration::ZERO,
            allow_close: false,
            typed: String::new(),
            work_min,
            break_min,
            long_min,
            cycles,
            mode: saved.mode,
            hard_challenge: saved.hard_challenge,
            widget_scale: saved.widget_scale,
            widget_opacity: saved.widget_opacity,
            opacity_bg_only: saved.opacity_bg_only,
            borderless: saved.borderless,
            click_through: saved.click_through,
            widget_x: saved.widget_x,
            widget_y: saved.widget_y,
            alt_held: false,
            editor_open: false,
            challenge: ActiveChallenge::default(),
            unlock_word: cli.unlock.to_lowercase(),
            skip_word: cli.skip_word.to_lowercase(),
        }
    }

    pub fn current_settings(&self) -> Settings {
        let mut s = Settings {
            work: self.work_min,
            break_min: self.break_min,
            long_break: self.long_min,
            cycles: self.cycles,
            mode: self.mode,
            hard_challenge: self.hard_challenge,
            widget_scale: self.widget_scale,
            widget_opacity: self.widget_opacity,
            opacity_bg_only: self.opacity_bg_only,
            borderless: self.borderless,
            click_through: self.click_through,
            widget_x: self.widget_x,
            widget_y: self.widget_y,
        };
        s.sanitize();
        s
    }

    pub fn persist_settings(&self) {
        if !cfg!(test) {
            save_settings(&self.current_settings());
        }
    }

    pub fn phase_minutes(&self, phase: Phase) -> u32 {
        match phase {
            Phase::Work => self.work_min,
            Phase::Rest => self.break_min,
            Phase::LongRest => self.long_min,
        }
    }

    pub fn remaining(&self) -> Duration {
        if self.paused {
            return self.paused_left;
        }
        self.end_at.saturating_duration_since(Instant::now())
    }

    pub fn enter_setup(&mut self) {
        self.view = ViewMode::Setup;
        self.locked = false;
        self.paused = false;
        self.editor_open = false;
        self.challenge.close();
        self.typed.clear();
    }

    pub fn stop_session(&mut self) -> Result<(), String> {
        if self.mode == FocusMode::Hard {
            return Err("در حالت سخت (Hard Mode) امکان توقف وجود ندارد.".to_string());
        }
        self.enter_setup();
        Ok(())
    }

    pub fn start_session(
        &mut self,
        work_raw: &str,
        break_raw: &str,
        long_raw: &str,
        cycles_raw: &str,
        mode: FocusMode,
        hard_challenge: HardChallengeKind,
    ) -> Result<(), String> {
        let w = validate_field(work_raw, 1, 240, "زمان کار")?;
        let b = validate_field(break_raw, 1, 120, "استراحت کوتاه")?;
        let l = validate_field(long_raw, 1, 180, "استراحت بلند")?;
        let c = validate_field(cycles_raw, 1, 24, "تعداد دوره‌ها")?;

        self.work_min = w;
        self.break_min = b;
        self.long_min = l;
        self.cycles = c;
        self.mode = mode;
        self.hard_challenge = hard_challenge;
        self.persist_settings();

        self.start_from_current();
        Ok(())
    }

    pub fn start_from_current(&mut self) {
        self.cycle = 1;
        self.phase = Phase::Work;
        self.total_secs = u64::from(self.work_min) * 60;
        self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
        self.paused = false;
        self.locked = false;
        self.editor_open = false;
        self.challenge.close();
        self.view = ViewMode::Work;
        self.typed.clear();
    }

    pub fn toggle_pause(&mut self) {
        match (self.view, self.mode) {
            (ViewMode::Work, _) => {}
            (ViewMode::Rest, FocusMode::Normal) => {}
            _ => return,
        }
        if self.paused {
            self.end_at = Instant::now() + self.paused_left;
            self.paused = false;
        } else {
            self.paused_left = self.end_at.saturating_duration_since(Instant::now());
            self.paused = true;
        }
    }

    pub fn adjust_remaining_secs(&mut self, delta: i64) -> Result<(), String> {
        if self.mode == FocusMode::Hard {
            return Err("در حالت سخت امکان ویرایش زمان وجود ندارد.".to_string());
        }
        if self.view == ViewMode::Setup {
            return Ok(());
        }
        let cur = self.remaining().as_secs() as i64;
        let next = (cur + delta).clamp(10, 240 * 60) as u64;
        if next > self.total_secs {
            self.total_secs = next;
        }
        if self.paused {
            self.paused_left = Duration::from_secs(next);
        } else {
            self.end_at = Instant::now() + Duration::from_secs(next);
        }
        Ok(())
    }

    pub fn update_live_config(
        &mut self,
        remaining_mins_raw: Option<&str>,
        work_raw: &str,
        break_raw: &str,
        long_raw: &str,
        cycles_raw: &str,
    ) -> Result<(), String> {
        if self.mode == FocusMode::Hard {
            return Err("در حالت سخت امکان ویرایش زمان وجود ندارد.".to_string());
        }
        let w = validate_field(work_raw, 1, 240, "زمان کار")?;
        let b = validate_field(break_raw, 1, 120, "استراحت کوتاه")?;
        let l = validate_field(long_raw, 1, 180, "استراحت بلند")?;
        let c = validate_field(cycles_raw, self.cycle.max(1), 24, "تعداد دوره‌ها")?;

        if let Some(rem_str) = remaining_mins_raw {
            let trimmed = rem_str.trim();
            if !trimmed.is_empty() {
                let rem_min = validate_field(trimmed, 1, 240, "دقیقهٔ باقی‌مانده")?;
                let next_secs = u64::from(rem_min) * 60;
                if next_secs > self.total_secs {
                    self.total_secs = next_secs;
                }
                if self.paused {
                    self.paused_left = Duration::from_secs(next_secs);
                } else {
                    self.end_at = Instant::now() + Duration::from_secs(next_secs);
                }
            }
        }

        self.work_min = w;
        self.break_min = b;
        self.long_min = l;
        self.cycles = c;
        self.persist_settings();
        Ok(())
    }

    pub fn set_appearance(
        &mut self,
        scale: f64,
        opacity: f64,
        opacity_bg_only: bool,
        borderless: bool,
        click_through: bool,
        mode: Option<FocusMode>,
        hard_challenge: Option<HardChallengeKind>,
    ) {
        self.widget_scale = scale.clamp(0.75, 1.80);
        self.widget_opacity = opacity.clamp(0.20, 1.00);
        self.opacity_bg_only = opacity_bg_only;
        self.borderless = borderless;
        self.click_through = click_through;
        if self.view == ViewMode::Setup {
            if let Some(m) = mode {
                self.mode = m;
            }
            if let Some(hc) = hard_challenge {
                self.hard_challenge = hc;
            }
        }
        self.persist_settings();
    }

    /// Advances to the next phase. Returns `true` when all cycles have finished.
    pub fn next_phase(&mut self) -> bool {
        self.editor_open = false;
        self.challenge.close();
        if self.phase == Phase::Work {
            if self.cycle >= self.cycles {
                return true;
            }
            self.phase = if self.cycle % 4 == 0 {
                Phase::LongRest
            } else {
                Phase::Rest
            };
            self.total_secs = u64::from(self.phase_minutes(self.phase)) * 60;
            self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
            self.view = ViewMode::Rest;
            self.locked = true;
            self.paused = false;
        } else {
            self.cycle += 1;
            self.phase = Phase::Work;
            self.total_secs = u64::from(self.work_min) * 60;
            self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
            self.view = ViewMode::Work;
            self.locked = false;
            self.paused = false;
        }
        false
    }

    pub fn skip_current_phase(&mut self) -> Result<bool, String> {
        if self.mode == FocusMode::Hard {
            return Err("در حالت سخت امکان رد کردن مرحله وجود ندارد.".to_string());
        }
        Ok(self.next_phase())
    }

    pub fn push_typed_str(&mut self, text: &str) -> TypedCommand {
        for ch in text.chars() {
            for lower in ch.to_lowercase() {
                self.typed.push(lower);
            }
        }
        let count = self.typed.chars().count();
        if count > 40 {
            let drop_n = count - 40;
            if let Some((idx, _)) = self.typed.char_indices().nth(drop_n) {
                self.typed.drain(..idx);
            }
        }

        if !self.unlock_word.is_empty() && self.typed.ends_with(&self.unlock_word) {
            self.typed.clear();
            if self.mode == FocusMode::Hard {
                return TypedCommand::OpenChallenge;
            }
            return TypedCommand::Unlock;
        }
        if self.locked
            && self.mode == FocusMode::Normal
            && !self.skip_word.is_empty()
            && self.typed.ends_with(&self.skip_word)
        {
            self.typed.clear();
            return TypedCommand::Skip;
        }
        TypedCommand::None
    }

    pub fn snapshot(&self) -> UiSnapshot {
        let rem = self.remaining();
        let remaining_secs = rem.as_secs();
        let clock_text = format!("{:02}:{:02}", remaining_secs / 60, remaining_secs % 60);
        let progress = if self.total_secs > 0 {
            let elapsed = self.total_secs as f64 - rem.as_secs_f64();
            (elapsed / self.total_secs as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pre_break_warning =
            self.view == ViewMode::Work && !self.paused && remaining_secs > 0 && remaining_secs <= 30;

        let vs = virtual_screen();
        let (pw, ph) = primary_screen();
        let cx = ((-vs.x) as f64 + pw as f64 * 0.5) / vs.w as f64 * 100.0;
        let cy = ((-vs.y) as f64 + ph as f64 * 0.5) / vs.h as f64 * 100.0;

        UiSnapshot {
            view: self.view,
            phase: self.phase,
            phase_label: self.phase.label().to_string(),
            mode: self.mode,
            hard_challenge: self.hard_challenge,
            cycle: self.cycle,
            cycles: self.cycles,
            work_min: self.work_min,
            break_min: self.break_min,
            long_min: self.long_min,
            locked: self.locked,
            paused: self.paused,
            pre_break_warning,
            clock_text,
            remaining_secs,
            progress,
            unlock_word: self.unlock_word.clone(),
            skip_word: self.skip_word.clone(),
            widget_scale: self.widget_scale,
            widget_opacity: self.widget_opacity,
            opacity_bg_only: self.opacity_bg_only,
            borderless: self.borderless,
            click_through: self.click_through,
            alt_held: self.alt_held,
            editor_open: self.editor_open,
            challenge: self.challenge.snapshot(),
            primary_center_pct_x: cx.clamp(10.0, 90.0),
            primary_center_pct_y: cy.clamp(10.0, 90.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_state() -> AppState {
        AppState::new(CliArgs {
            work: 25,
            break_min: 5,
            long_break: 15,
            cycles: 5,
            start: false,
            unlock: "unlock".to_string(),
            skip_word: "skip".to_string(),
        })
    }

    #[test]
    fn cycles_and_long_break_every_four() {
        let mut s = make_state();
        assert!(s
            .start_session("25", "5", "15", "5", FocusMode::Normal, HardChallengeKind::RandomText)
            .is_ok());
        for c in 1..=4 {
            assert!(!s.next_phase());
            assert_eq!(
                s.phase,
                if c % 4 == 0 {
                    Phase::LongRest
                } else {
                    Phase::Rest
                }
            );
            assert!(s.locked);
            assert!(!s.next_phase());
            assert_eq!(s.phase, Phase::Work);
            assert_eq!(s.cycle, c + 1);
        }
        assert!(s.next_phase());
    }

    #[test]
    fn normal_vs_hard_mode_restrictions() {
        let mut s = make_state();
        assert!(s
            .start_session("30", "5", "20", "4", FocusMode::Hard, HardChallengeKind::Math)
            .is_ok());

        // Hard mode blocks live edit, stop, skip, and normal unlock
        assert!(s.adjust_remaining_secs(300).is_err());
        assert!(s.stop_session().is_err());
        assert!(s.skip_current_phase().is_err());
        assert_eq!(s.push_typed_str("unlock"), TypedCommand::OpenChallenge);

        // Rest pause is blocked in Hard mode
        assert!(!s.next_phase());
        s.toggle_pause();
        assert!(!s.paused);
        assert_eq!(s.push_typed_str("skip"), TypedCommand::None);
    }

    #[test]
    fn normal_mode_allows_live_edit_and_rest_pause() {
        let mut s = make_state();
        assert!(s
            .start_session("30", "5", "20", "4", FocusMode::Normal, HardChallengeKind::RandomText)
            .is_ok());
        s.cycle = 2;
        assert!(s
            .update_live_config(Some("12"), "40", "8", "25", "4")
            .is_ok());
        assert_eq!(s.cycle, 2); // Current cycle preserved!
        assert_eq!(s.work_min, 40);
        let rem = s.remaining().as_secs();
        assert!(rem >= 11 * 60 && rem <= 12 * 60);

        // Rest pause works in Normal mode
        assert!(!s.next_phase());
        s.toggle_pause();
        assert!(s.paused);
    }

    #[test]
    fn hard_challenge_random_text_and_math_reset_on_error() {
        let mut ch = ActiveChallenge::default();
        ch.open(HardChallengeKind::RandomText);
        let first_prompt = ch.prompt.clone();
        assert_eq!(first_prompt.len(), 40);
        assert_eq!(ch.submit_answer("wrong"), Ok(false));
        assert_ne!(ch.prompt, first_prompt);
        let exact = ch.prompt.clone();
        assert_eq!(ch.submit_answer(&exact), Ok(true));

        ch.open(HardChallengeKind::Math);
        assert_eq!(ch.step, 1);
        assert_eq!(ch.total_steps, 4);
        for expected_step in 1..=4 {
            assert_eq!(ch.step, expected_step);
            let ans = ch.expected.clone();
            let done = ch.submit_answer(&ans).unwrap();
            assert_eq!(done, expected_step == 4);
        }
    }
}
