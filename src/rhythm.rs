//! Work / small / big break timing, two presentation phases, idle reset.

use crate::config::Config;

/// Timing knobs (defaults match SPEC §0 / [`Config::default`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RhythmParams {
    pub small_every: u64,
    pub small_for: u64,
    pub big_after: u64,
    pub big_for: u64,
    pub max_ignore: u64,
}

impl Default for RhythmParams {
    fn default() -> Self {
        let c = Config::default();
        Self::from_config(&c)
    }
}

impl RhythmParams {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            small_every: cfg.small_every,
            small_for: cfg.small_for,
            big_after: cfg.big_after,
            big_for: cfg.big_for,
            max_ignore: cfg.max_ignore,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakKind {
    Small,
    Big,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakPresentation {
    None,
    Phase1,
    Phase2,
}

/// Why phase 2 replaced the small window (see [`Rhythm::tick`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase2Entry {
    IdleDuringPhase1,
    IgnoredUntilMaxIgnore,
}

/// Observable rhythm outputs for present / audio / control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RhythmSnapshot {
    pub presentation: BreakPresentation,
    pub break_kind: Option<BreakKind>,
    pub break_elapsed_secs: u64,
    pub break_total_secs: u64,
    pub small_every_secs: u64,
    pub max_ignore_secs: u64,
    pub phase2_entry: Option<Phase2Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Working { work_elapsed: u64 },
    Break {
        kind: BreakKind,
        phase: BreakPresentation,
        started_at: u64,
        ignore_while_active: u64,
        phase2_entry: Option<Phase2Entry>,
    },
}

/// Break state machine; time is supplied on each [`Rhythm::tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rhythm {
    params: RhythmParams,
    mode: Mode,
    small_breaks_since_big: u64,
    last_activity: u64,
    last_tick: u64,
    ticked: bool,
    /// True after a real input sample. Clock-only startup is not activity.
    seen_activity: bool,
    /// Idle seconds from the platform (XScreenSaver). `None` means no sample.
    measured_idle: Option<u64>,
}

impl Rhythm {
    pub fn new(params: RhythmParams) -> Self {
        Self {
            params,
            mode: Mode::Working { work_elapsed: 0 },
            small_breaks_since_big: 0,
            last_activity: 0,
            last_tick: 0,
            ticked: false,
            seen_activity: false,
            measured_idle: None,
        }
    }

    pub fn from_config(cfg: &Config) -> Self {
        Self::new(RhythmParams::from_config(cfg))
    }

    pub fn params(&self) -> &RhythmParams {
        &self.params
    }

    /// Replace timing knobs. The current mode stays in progress.
    pub fn apply_params(&mut self, params: RhythmParams) {
        self.params = params;
    }

    pub fn snapshot(&self) -> RhythmSnapshot {
        let small_every_secs = self.params.small_every;
        let max_ignore_secs = self.params.max_ignore;
        match self.mode {
            Mode::Working { .. } => RhythmSnapshot {
                presentation: BreakPresentation::None,
                break_kind: None,
                break_elapsed_secs: 0,
                break_total_secs: 0,
                small_every_secs,
                max_ignore_secs,
                phase2_entry: None,
            },
            Mode::Break {
                kind,
                phase,
                started_at,
                phase2_entry,
                ..
            } => {
                let break_total_secs = self.break_duration(kind);
                let break_elapsed_secs = self.last_tick.saturating_sub(started_at);
                RhythmSnapshot {
                    presentation: phase,
                    break_kind: Some(kind),
                    break_elapsed_secs,
                    break_total_secs,
                    small_every_secs,
                    max_ignore_secs,
                    phase2_entry: if phase == BreakPresentation::Phase2 {
                        phase2_entry
                    } else {
                        None
                    },
                }
            }
        }
    }

    /// Last input time in the same second domain as [`Self::tick`].
    pub fn record_activity(&mut self, at: u64) {
        self.last_activity = at;
        self.seen_activity = true;
    }

    /// Platform idle reading in seconds. Missing samples must not look like absence.
    pub fn note_measured_idle(&mut self, idle_secs: u64) {
        self.measured_idle = Some(idle_secs);
        if idle_secs == 0 {
            self.seen_activity = true;
        }
    }

    /// Keyboard only (SPEC §5 — phase 2 dismiss).
    pub fn record_keyboard(&mut self, at: u64) {
        self.seen_activity = true;
        if let Mode::Break {
            phase: BreakPresentation::Phase2,
            ..
        } = self.mode
        {
            self.dismiss_phase2();
            return;
        }
        self.last_activity = at;
    }

    /// End the current break early during phase 1 (SPEC §5 defer); work resumes.
    pub fn postpone_break(&mut self, now: u64) {
        if let Mode::Break {
            phase: BreakPresentation::Phase1,
            phase2_entry: None,
            ..
        } = self.mode
        {
            self.mode = Mode::Working { work_elapsed: 0 };
            self.last_tick = now;
        }
    }

    /// Advance state to `now` (monotonic seconds). First call may use any `now`.
    pub fn tick(&mut self, now: u64) {
        if crate::control::is_active() {
            crate::control::poll_defer(self, now);
        }
        if !self.ticked {
            self.last_tick = now;
            self.last_activity = now;
            self.ticked = true;
            return;
        }

        let measured = self.measured_idle.take();
        let since_activity = now.saturating_sub(self.last_activity);
        let idle = measured.unwrap_or(since_activity);
        // A long absence resets the cycle. No sample and no observed input is
        // not an absence: otherwise the first break never starts and the cat
        // never appears (work and idle hit `:small-every` on the same tick).
        let idle_resets = match measured {
            Some(secs) => secs >= self.params.small_every,
            None => self.seen_activity && since_activity >= self.params.small_every,
        };
        if idle_resets {
            self.reset_cycle(now);
            return;
        }

        let delta = now.saturating_sub(self.last_tick);
        self.last_tick = now;

        match self.mode {
            Mode::Working { ref mut work_elapsed } => {
                *work_elapsed = work_elapsed.saturating_add(delta);
                if *work_elapsed >= self.params.small_every {
                    self.begin_break(now);
                }
            }
            Mode::Break {
                kind,
                ref mut phase,
                started_at,
                ref mut ignore_while_active,
                ref mut phase2_entry,
            } => {
                let duration = match kind {
                    BreakKind::Small => self.params.small_for,
                    BreakKind::Big => self.params.big_for,
                };
                let elapsed = now.saturating_sub(started_at);
                if elapsed >= duration {
                    self.finish_break();
                    return;
                }

                if *phase == BreakPresentation::Phase1 {
                    if idle > 0 {
                        *phase = BreakPresentation::Phase2;
                        *phase2_entry = Some(Phase2Entry::IdleDuringPhase1);
                        *ignore_while_active = 0;
                    } else {
                        *ignore_while_active =
                            ignore_while_active.saturating_add(delta);
                        if *ignore_while_active >= self.params.max_ignore {
                            *phase = BreakPresentation::Phase2;
                            *phase2_entry = Some(Phase2Entry::IgnoredUntilMaxIgnore);
                        }
                    }
                }
            }
        }
    }

    /// Phase-2 dismiss (SPEC §5); returns to phase 1 for the same break.
    pub fn dismiss_phase2(&mut self) {
        if let Mode::Break {
            phase,
            ignore_while_active,
            phase2_entry,
            ..
        } = &mut self.mode
        {
            if *phase == BreakPresentation::Phase2 {
                *phase = BreakPresentation::Phase1;
                *ignore_while_active = 0;
                *phase2_entry = None;
            }
        }
    }

    fn break_duration(&self, kind: BreakKind) -> u64 {
        match kind {
            BreakKind::Small => self.params.small_for,
            BreakKind::Big => self.params.big_for,
        }
    }

    fn next_break_kind(&self) -> BreakKind {
        if self.small_breaks_since_big >= self.params.big_after {
            BreakKind::Big
        } else {
            BreakKind::Small
        }
    }

    fn begin_break(&mut self, now: u64) {
        let kind = self.next_break_kind();
        self.mode = Mode::Break {
            kind,
            phase: BreakPresentation::Phase1,
            started_at: now,
            ignore_while_active: 0,
            phase2_entry: None,
        };
    }

    fn finish_break(&mut self) {
        let kind = match self.mode {
            Mode::Break { kind, .. } => kind,
            Mode::Working { .. } => return,
        };
        match kind {
            BreakKind::Small => {
                self.small_breaks_since_big = self.small_breaks_since_big.saturating_add(1);
            }
            BreakKind::Big => {
                self.small_breaks_since_big = 0;
            }
        }
        self.mode = Mode::Working { work_elapsed: 0 };
    }

    fn reset_cycle(&mut self, now: u64) {
        self.small_breaks_since_big = 0;
        self.mode = Mode::Working { work_elapsed: 0 };
        self.last_tick = now;
        self.last_activity = now;
        self.measured_idle = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_params() -> RhythmParams {
        RhythmParams {
            small_every: 100,
            small_for: 10,
            big_after: 3,
            big_for: 30,
            max_ignore: 50,
        }
    }

    fn snap_idle() -> RhythmSnapshot {
        let p = test_params();
        RhythmSnapshot {
            presentation: BreakPresentation::None,
            break_kind: None,
            break_elapsed_secs: 0,
            break_total_secs: 0,
            small_every_secs: p.small_every,
            max_ignore_secs: p.max_ignore,
            phase2_entry: None,
        }
    }

    fn snap_break(phase: BreakPresentation, kind: BreakKind, elapsed: u64) -> RhythmSnapshot {
        let p = test_params();
        let total = match kind {
            BreakKind::Small => p.small_for,
            BreakKind::Big => p.big_for,
        };
        RhythmSnapshot {
            presentation: phase,
            break_kind: Some(kind),
            break_elapsed_secs: elapsed,
            break_total_secs: total,
            small_every_secs: p.small_every,
            max_ignore_secs: p.max_ignore,
            phase2_entry: None,
        }
    }

    fn advance_work(mut r: Rhythm, secs: u64) -> Rhythm {
        for t in 1..=secs {
            r.record_activity(t);
            r.tick(t);
        }
        r
    }

    #[test]
    fn default_params_match_spec_section_0() {
        let p = RhythmParams::default();
        assert_eq!(p.small_every, 1200);
        assert_eq!(p.small_for, 20);
        assert_eq!(p.big_after, 3);
        assert_eq!(p.big_for, 60);
        assert_eq!(p.max_ignore, 300);
        assert_eq!(p.small_every, Config::default().small_every);
    }

    #[test]
    fn work_then_small_break_phase1() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        assert_eq!(
            r.snapshot(),
            snap_break(BreakPresentation::Phase1, BreakKind::Small, 0)
        );
    }

    #[test]
    fn small_break_ends_after_small_for() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        for t in 101..=110 {
            r.tick(t);
        }
        assert_eq!(r.snapshot(), snap_idle());
        assert_eq!(r.small_breaks_since_big, 1);
    }

    #[test]
    fn fourth_break_is_big_after_three_smalls() {
        let mut r = Rhythm::new(test_params());
        let mut t = 0u64;
        r.record_activity(t);
        r.tick(t);
        for cycle in 0..3 {
            for _ in 0..100 {
                t += 1;
                r.record_activity(t);
                r.tick(t);
            }
            assert_eq!(
                r.snapshot().break_kind,
                Some(BreakKind::Small),
                "cycle {cycle}"
            );
            for _ in 0..10 {
                t += 1;
                r.tick(t);
            }
        }
        for _ in 0..100 {
            t += 1;
            r.record_activity(t);
            r.tick(t);
        }
        assert_eq!(r.snapshot().break_kind, Some(BreakKind::Big));
    }

    #[test]
    fn big_break_last_big_for() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r.small_breaks_since_big = 3;
        r.mode = Mode::Working {
            work_elapsed: 99,
        };
        r.record_activity(100);
        r.tick(100);
        assert_eq!(r.snapshot().break_kind, Some(BreakKind::Big));
        for t in 101..=129 {
            r.tick(t);
        }
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
        r.tick(130);
        assert_eq!(r.snapshot().presentation, BreakPresentation::None);
        assert_eq!(r.small_breaks_since_big, 0);
    }

    #[test]
    fn phase1_idle_moves_to_phase2() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        r.tick(101);
        assert_eq!(
            r.snapshot().presentation,
            BreakPresentation::Phase2
        );
    }

    #[test]
    fn phase1_active_ignore_moves_to_phase2() {
        let mut r = Rhythm::new(RhythmParams {
            small_every: 100,
            small_for: 80,
            big_after: 3,
            big_for: 30,
            max_ignore: 50,
        });
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        for t in 101..=150 {
            r.record_activity(t);
            r.tick(t);
        }
        assert_eq!(
            r.snapshot().presentation,
            BreakPresentation::Phase2
        );
    }

    #[test]
    fn idle_while_working_resets_cycle() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        for t in 1..=50 {
            r.record_activity(t);
            r.tick(t);
        }
        r.tick(150);
        assert_eq!(r.small_breaks_since_big, 0);
        assert_eq!(r.snapshot(), snap_idle());
        match r.mode {
            Mode::Working { work_elapsed } => assert_eq!(work_elapsed, 0),
            _ => panic!("expected working"),
        }
    }

    #[test]
    fn idle_during_break_resets_cycle() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        r.tick(250);
        assert_eq!(r.small_breaks_since_big, 0);
        assert_eq!(r.snapshot().presentation, BreakPresentation::None);
    }

    #[test]
    fn dismiss_phase2_returns_to_phase1() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        r.tick(101);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
        r.dismiss_phase2();
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase1);
    }

    #[test]
    fn phase2_keyboard_dismisses() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        r.tick(101);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
        r.record_keyboard(102);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase1);
    }

    #[test]
    fn phase2_mouse_does_not_dismiss() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        r.tick(101);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
        r.record_activity(102);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
    }

    #[test]
    fn postpone_break_only_in_phase1() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase1);
        r.postpone_break(101);
        assert_eq!(r.snapshot().presentation, BreakPresentation::None);

        for t in 102..=201 {
            r.record_activity(t);
            r.tick(t);
        }
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase1);
        r.tick(202);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
        r.postpone_break(202);
        assert_eq!(r.snapshot().presentation, BreakPresentation::Phase2);
    }

    #[test]
    fn no_input_sample_still_reaches_phase1() {
        let mut r = Rhythm::new(test_params());
        r.tick(0);
        for t in 1..=100 {
            r.tick(t);
        }
        assert_eq!(
            r.snapshot().presentation,
            BreakPresentation::Phase1,
            "work clock must open the cat when idle was never measured"
        );
    }

    #[test]
    fn measured_idle_resets_before_the_break() {
        let mut r = Rhythm::new(test_params());
        r.tick(0);
        for t in 1..=100 {
            r.note_measured_idle(t);
            r.tick(t);
        }
        assert_eq!(r.snapshot().presentation, BreakPresentation::None);
        match r.mode {
            Mode::Working { work_elapsed } => assert_eq!(work_elapsed, 0),
            _ => panic!("expected working"),
        }
    }

    #[test]
    fn apply_params_updates_running_rhythm() {
        let mut rhythm = Rhythm::new(test_params());
        rhythm.record_activity(0);
        rhythm.tick(0);
        rhythm.tick(6);
        assert_eq!(rhythm.snapshot().presentation, BreakPresentation::None);
        // Fresh input keeps the idle reset from eating the shorter interval.
        rhythm.record_activity(6);
        rhythm.apply_params(RhythmParams {
            small_every: 5,
            ..test_params()
        });
        rhythm.tick(7);
        assert_eq!(rhythm.snapshot().presentation, BreakPresentation::Phase1);
        assert_eq!(rhythm.params().small_every, 5);
    }

    #[test]
    fn from_config_uses_loaded_values() {
        let cfg = Config {
            small_every: 60,
            small_for: 5,
            big_after: 2,
            big_for: 15,
            max_ignore: 10,
            ..Config::default()
        };
        let r = Rhythm::from_config(&cfg);
        assert_eq!(r.params().small_every, 60);
        assert_eq!(r.params().big_after, 2);
    }

    #[test]
    fn snapshot_counts_break_elapsed() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        for t in 101..=104 {
            r.tick(t);
        }
        let s = r.snapshot();
        assert_eq!(s.break_elapsed_secs, 4);
        assert_eq!(s.break_total_secs, 10);
        assert_eq!(s.small_every_secs, 100);
    }

    #[test]
    fn snapshot_records_phase2_idle_entry() {
        let mut r = Rhythm::new(test_params());
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        r.tick(101);
        let s = r.snapshot();
        assert_eq!(s.presentation, BreakPresentation::Phase2);
        assert_eq!(s.phase2_entry, Some(Phase2Entry::IdleDuringPhase1));
        assert_eq!(s.break_elapsed_secs, 1);
    }

    #[test]
    fn snapshot_records_phase2_ignore_entry() {
        let mut r = Rhythm::new(RhythmParams {
            small_every: 100,
            small_for: 80,
            big_after: 3,
            big_for: 30,
            max_ignore: 50,
        });
        r.record_activity(0);
        r.tick(0);
        r = advance_work(r, 100);
        for t in 101..=150 {
            r.record_activity(t);
            r.tick(t);
        }
        let s = r.snapshot();
        assert_eq!(s.phase2_entry, Some(Phase2Entry::IgnoredUntilMaxIgnore));
    }
}