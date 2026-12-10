use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::cli::CliArgs;
use crate::settings::{
    load_settings, save_settings, FocusMode, HardChallengeKind, Settings, MAX_BREAK_MIN,
    MAX_CYCLES, MAX_WORK_MIN, MIN_BREAK_MIN, MIN_CYCLES, MIN_WORK_MIN,
};
use crate::siteblock::{apply_block, remove_block};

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
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Work => "کار",
            Phase::Rest => "استراحت",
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
    pub borderless: bool,
    pub click_through: bool,
    pub alt_held: bool,
    pub editor_open: bool,
    pub challenge: HardChallengeSnapshot,
    /// Sites configured for blocking in Hard Mode.
    pub blocked_sites: Vec<String>,
    /// Whether the hosts-file block is currently applied.
    pub sites_blocked: bool,
    /// Why applying the block failed, if it did (e.g. app not run as admin).
    pub site_block_error: Option<String>,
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

/// Counter mixed into every challenge seed so two challenges created in
/// the same nanosecond still get different seeds.
static NEXT_SEED: AtomicU64 = AtomicU64::new(0);

impl Default for ActiveChallenge {
    fn default() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(42);
        // Mix wall-clock time with the process id and a per-process
        // counter. This is still NOT cryptographic randomness — the hard
        // challenge is self-discipline, not a security boundary — but the
        // seed is no longer guessable from the clock alone.
        let counter = NEXT_SEED.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id() as u64;
        let seed = nanos
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ pid.wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ counter.wrapping_mul(0x94D0_49BB_1331_11EB)
            ^ 0xA5A5_5A5A_1234_5678;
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
            seed,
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
                self.prompt = "دکمهٔ زیر را ۲۰ ثانیه بدون رها کردن نگه دار".to_string();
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
    pub cycles: u32,
    pub mode: FocusMode,
    pub hard_challenge: HardChallengeKind,
    pub blocked_sites: Vec<String>,
    pub sites_blocked: bool,
    pub site_block_error: Option<String>,

    pub widget_scale: f64,
    pub widget_opacity: f64,
    pub borderless: bool,
    pub click_through: bool,
    pub widget_x: Option<i32>,
    pub widget_y: Option<i32>,

    pub alt_held: bool,
    pub editor_open: bool,
    pub pre_break_chimed: bool,
    pub challenge: ActiveChallenge,

    pub unlock_word: String,
    pub skip_word: String,
}

impl AppState {
    pub fn new(cli: CliArgs) -> Self {
        let saved = load_settings();
        // CLI values bypass start_session()'s validate_field(), so clamp
        // them here to the same ranges; 0 still means "not provided".
        let work_min = if cli.work > 0 { cli.work } else { saved.work };
        let work_min = work_min.clamp(MIN_WORK_MIN, MAX_WORK_MIN);
        let break_min = if cli.break_min > 0 { cli.break_min } else { saved.break_min };
        let break_min = break_min.clamp(MIN_BREAK_MIN, MAX_BREAK_MIN);
        let cycles = if cli.cycles > 0 { cli.cycles } else { saved.cycles };
        let cycles = cycles.clamp(MIN_CYCLES, MAX_CYCLES);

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
            cycles,
            mode: saved.mode,
            hard_challenge: saved.hard_challenge,
            blocked_sites: saved.blocked_sites,
            sites_blocked: false,
            site_block_error: None,
            widget_scale: saved.widget_scale,
            widget_opacity: saved.widget_opacity,
            borderless: saved.borderless,
            click_through: saved.click_through,
            widget_x: saved.widget_x,
            widget_y: saved.widget_y,
            alt_held: false,
            editor_open: false,
            pre_break_chimed: false,
            challenge: ActiveChallenge::default(),
            unlock_word: cli.unlock.to_lowercase(),
            skip_word: cli.skip_word.to_lowercase(),
        }
    }

    pub fn current_settings(&self) -> Settings {
        let mut s = Settings {
            work: self.work_min,
            break_min: self.break_min,
            cycles: self.cycles,
            mode: self.mode,
            hard_challenge: self.hard_challenge,
            blocked_sites: self.blocked_sites.clone(),
            widget_scale: self.widget_scale,
            widget_opacity: self.widget_opacity,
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
        }
    }

    pub fn remaining(&self) -> Duration {
        if self.paused {
            return self.paused_left;
        }
        self.end_at.saturating_duration_since(Instant::now())
    }

    pub fn is_pre_break_warning(&self) -> bool {
        let secs = self.remaining().as_secs();
        self.view == ViewMode::Work && !self.paused && secs > 0 && secs <= 30
    }

    pub fn enter_setup(&mut self) {
        self.view = ViewMode::Setup;
        self.locked = false;
        self.paused = false;
        self.editor_open = false;
        self.pre_break_chimed = false;
        self.challenge.close();
        self.typed.clear();
        // Leaving the session also lifts the site block.
        self.refresh_site_block();
    }

    /// Applies the hosts-file site block while a Hard Mode session is
    /// active, and removes it in every other case (Normal mode, setup,
    /// session over). In tests the real hosts file is never touched: the
    /// block is treated as successfully applied instead.
    pub fn refresh_site_block(&mut self) {
        if self.view != ViewMode::Setup
            && self.mode == FocusMode::Hard
            && !self.blocked_sites.is_empty()
        {
            if cfg!(test) {
                self.sites_blocked = true;
                self.site_block_error = None;
            } else {
                match apply_block(&self.blocked_sites) {
                    Ok(()) => {
                        self.sites_blocked = true;
                        self.site_block_error = None;
                    }
                    Err(e) => {
                        self.sites_blocked = false;
                        self.site_block_error = Some(e);
                    }
                }
            }
        } else {
            if !cfg!(test) {
                let _ = remove_block();
            }
            self.sites_blocked = false;
            self.site_block_error = None;
        }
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
        cycles_raw: &str,
        mode: FocusMode,
        hard_challenge: HardChallengeKind,
    ) -> Result<(), String> {
        let w = validate_field(work_raw, MIN_WORK_MIN, MAX_WORK_MIN, "زمان کار")?;
        let b = validate_field(break_raw, MIN_BREAK_MIN, MAX_BREAK_MIN, "زمان استراحت")?;
        let c = validate_field(cycles_raw, MIN_CYCLES, MAX_CYCLES, "تعداد دوره‌ها")?;

        self.work_min = w;
        self.break_min = b;
        self.cycles = c;
        self.mode = mode;
        self.hard_challenge = hard_challenge;
        self.persist_settings();

        self.start_from_current();
        self.refresh_site_block();
        // A Hard session with sites configured must not start if the
        // block could not be applied (usually: not run as administrator).
        // Silently starting would let the user open the site anyway.
        if let Some(err) = &self.site_block_error {
            let err = err.clone();
            self.enter_setup();
            return Err(err);
        }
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
        self.pre_break_chimed = false;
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
        if next > 30 {
            self.pre_break_chimed = false;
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
        cycles_raw: &str,
    ) -> Result<(), String> {
        if self.mode == FocusMode::Hard {
            return Err("در حالت سخت امکان ویرایش زمان وجود ندارد.".to_string());
        }
        let w = validate_field(work_raw, MIN_WORK_MIN, MAX_WORK_MIN, "زمان کار")?;
        let b = validate_field(break_raw, MIN_BREAK_MIN, MAX_BREAK_MIN, "زمان استراحت")?;
        let c = validate_field(cycles_raw, self.cycle.max(1), MAX_CYCLES, "تعداد دوره‌ها")?;

        if let Some(rem_str) = remaining_mins_raw {
            let trimmed = rem_str.trim();
            if !trimmed.is_empty() {
                let rem_min = validate_field(trimmed, 1, 240, "دقیقهٔ باقی‌مانده")?;
                let next_secs = u64::from(rem_min) * 60;
                if next_secs > self.total_secs {
                    self.total_secs = next_secs;
                }
                if next_secs > 30 {
                    self.pre_break_chimed = false;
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
        self.cycles = c;
        self.persist_settings();
        Ok(())
    }

    pub fn set_appearance(
        &mut self,
        scale: f64,
        opacity: f64,
        borderless: bool,
        click_through: bool,
        mode: Option<FocusMode>,
        hard_challenge: Option<HardChallengeKind>,
    ) {
        self.widget_scale = scale.clamp(0.75, 1.80);
        self.widget_opacity = opacity.clamp(0.0, 1.00);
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
    /// Intentional: the session ends after the final work cycle — there is
    /// no trailing break after the last work interval.
    pub fn next_phase(&mut self) -> bool {
        self.editor_open = false;
        self.pre_break_chimed = false;
        self.challenge.close();
        if self.phase == Phase::Work {
            if self.cycle >= self.cycles {
                return true;
            }
            self.phase = Phase::Rest;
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
        let pre_break_warning = self.is_pre_break_warning();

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
            borderless: self.borderless,
            click_through: self.click_through,
            alt_held: self.alt_held,
            editor_open: self.editor_open,
            challenge: self.challenge.snapshot(),
            blocked_sites: self.blocked_sites.clone(),
            sites_blocked: self.sites_blocked,
            site_block_error: self.site_block_error.clone(),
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
            cycles: 4,
            start: false,
            unlock: "unlock".to_string(),
            skip_word: "skip".to_string(),
        })
    }

    #[test]
    fn cycles_alternate_work_and_rest() {
        let mut s = make_state();
        assert!(s
            .start_session("25", "5", "4", FocusMode::Normal, HardChallengeKind::RandomText)
            .is_ok());
        for c in 1..=3 {
            assert!(!s.next_phase());
            assert_eq!(s.phase, Phase::Rest);
            assert!(s.locked);
            assert!(!s.next_phase());
            assert_eq!(s.phase, Phase::Work);
            assert_eq!(s.cycle, c + 1);
        }
        assert!(s.next_phase());
    }

    #[test]
    fn cli_values_are_clamped_to_valid_ranges() {
        let s = AppState::new(CliArgs {
            work: 999,
            break_min: 999,
            cycles: 99,
            start: false,
            unlock: "unlock".to_string(),
            skip_word: "skip".to_string(),
        });
        assert_eq!(s.work_min, 240);
        assert_eq!(s.break_min, 120);
        assert_eq!(s.cycles, 24);
    }

    #[test]
    fn normal_vs_hard_mode_restrictions() {
        let mut s = make_state();
        assert!(s
            .start_session("30", "5", "4", FocusMode::Hard, HardChallengeKind::Math)
            .is_ok());

        assert!(s.adjust_remaining_secs(300).is_err());
        assert!(s.stop_session().is_err());
        assert!(s.skip_current_phase().is_err());
        assert_eq!(s.push_typed_str("unlock"), TypedCommand::OpenChallenge);

        assert!(!s.next_phase());
        s.toggle_pause();
        assert!(!s.paused);
        assert_eq!(s.push_typed_str("skip"), TypedCommand::None);
    }

    #[test]
    fn normal_mode_allows_live_edit_and_rest_pause() {
        let mut s = make_state();
        assert!(s
            .start_session("30", "5", "4", FocusMode::Normal, HardChallengeKind::RandomText)
            .is_ok());
        s.cycle = 2;
        assert!(s.update_live_config(Some("12"), "40", "8", "4").is_ok());
        assert_eq!(s.cycle, 2);
        assert_eq!(s.work_min, 40);
        assert_eq!(s.break_min, 8);
        let rem = s.remaining().as_secs();
        assert!(rem >= 11 * 60 && rem <= 12 * 60);

        assert!(!s.next_phase());
        s.toggle_pause();
        assert!(s.paused);
    }

    #[test]
    fn hard_session_applies_site_block_and_setup_removes_it() {
        let mut s = make_state();
        s.blocked_sites = vec!["instagram.com".to_string()];
        assert!(s
            .start_session("30", "5", "4", FocusMode::Hard, HardChallengeKind::Math)
            .is_ok());
        // In tests the real hosts file is never touched; the block is
        // treated as applied.
        assert!(s.sites_blocked);
        assert!(s.site_block_error.is_none());
        assert_eq!(s.snapshot().blocked_sites, vec!["instagram.com"]);

        s.enter_setup();
        assert!(!s.sites_blocked);
    }

    #[test]
    fn normal_session_never_applies_site_block() {
        let mut s = make_state();
        s.blocked_sites = vec!["instagram.com".to_string()];
        assert!(s
            .start_session("30", "5", "4", FocusMode::Normal, HardChallengeKind::RandomText)
            .is_ok());
        assert!(!s.sites_blocked);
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
