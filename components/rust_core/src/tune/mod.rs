//! The auto-tuner: the clock, the core voltage and a trim per chip while
//! the chips run.
//!
//! Four modes, picked in the settings:
//!
//! - `Manual` is no tuner: the frequency, voltage and trims as set.
//! - `Default` runs the board's defaults and never changes them.
//! - `Eco` climbs from the defaults while the joules per terahash fall,
//!   without adding voltage, and stops at the most efficient clock (or
//!   3 °C under the fans' limit, 80 % fan duty or 85 % of the power limit,
//!   whichever comes first).
//! - `Max` climbs from the manual setting (or the defaults, if higher)
//!   until 1 °C under the fans' limit, 97 % fan duty or 95 % of the power
//!   limit, adding voltage where errors appear.
//!
//! The search is that of lode's `tune.rs` (itself AxeForge's tuner): steps
//! of 12.5 MHz, each measured after a warm-up (2 minutes, then 5 minutes
//! of hashrate). Hardware errors at a step get up to four 10 mV voltage
//! bumps (`Max` only) before the climb stops there. At the best step the
//! voltage comes down while the hashrate holds, gets 10 mV back, and the
//! point locks.
//!
//! Then the chips, one by one (AxeForge's per-chip clocks, both ways): a
//! chip that gives less than 97 % of its clock's hashrate, or errs, has
//! cores failing and goes down 10 MHz; it stays down if it lost less than
//! a share of what the clock cut predicts, since those were hashes it was
//! not delivering. On `Max`, a chip at 98.5 % or better goes up 10 MHz and
//! keeps it if it gained at least half of it. A chip that fails a step
//! goes back and stays there.
//!
//! Then it watches, 10 minutes at a time. A point that runs too hot, draws
//! too much or errs backs off one step (or takes a raised chip down first,
//! the likely cause), so a warm afternoon slows the miner down instead of
//! tripping the overheat protection. On `Max` a window with clear headroom
//! climbs again, but never to a clock that erred; on `Eco` it only climbs
//! back to the efficiency peak it found.
//!
//! Where a fan PID holds the chips at a target, the chips sit at that
//! target whatever the clock until the fans run out, so the chip
//! temperature limits never fall below 1 °C over it (and stay 1 °C under
//! the fans' limit): fan duty and power say how much room is left.
//!
//! A measurement fails early on 10 s in a row over a hard limit: the chip
//! or regulator temperature, the input power, or the supply voltage
//! sagging toward the board's minimum. A missing temperature counts as too
//! hot: the tuner never climbs blind. While the chips have no work the
//! measurement starts over, since no work reads as no hashrate.
//!
//! Sans-IO, without firmware imports: [`Tuner::tick`] takes a [`Sample`]
//! every second and says which [`Move`] to make (a point and the trims);
//! `task.rs` applies it through the board's settings, where the power task
//! sets the voltage before a higher clock and after a lower one.

pub mod task;

pub const STEP_MHZ: f32 = 12.5;
pub const MV_STEP: u16 = 10;
pub const MAX_MV_BUMPS: u8 = 4;
pub const WARMUP_MS: u64 = 120_000;
pub const WINDOW_MS: u64 = 300_000;
pub const TRIM_WARMUP_MS: u64 = 60_000;
pub const WATCH_WINDOW_MS: u64 = 600_000;
/// Hardware errors that still count as stable, in percent of all hashes.
pub const MAX_ERR_PCT: f64 = 1.0;
pub const WORST_CHIP_PCT: f64 = 2.0;
pub const WATCH_MAX_ERR_PCT: f64 = 2.0;
pub const WATCH_WORST_CHIP_PCT: f64 = 3.0;
/// Measured over expected hashrate below this is unstable: chips that
/// drop work without reporting errors.
pub const MIN_HASH_RATIO: f64 = 0.92;
/// Over a hard limit this long ends a measurement.
pub const FAIL_MS: u64 = 10_000;
/// The tuner never goes below the defaults by more than this.
pub const FLOOR_BELOW_MHZ: f32 = 100.0;
/// Nor trims voltage below the defaults by more than this.
pub const TRIM_BELOW_MV: u16 = 50;
/// The supply may sag this close to the board's minimum, no closer.
pub const VIN_MARGIN_V: f32 = 0.25;
/// Over a fan PID's target, what still counts as the PID holding it.
pub const HELD_MARGIN_C: f32 = 1.0;
/// Eco: a J/TH difference smaller than this share is window noise.
pub const EFF_MARGIN: f64 = 0.01;
/// Eco: the climb ends after this many clearly worse steps.
pub const EFF_WORSE_STEPS: u8 = 2;
/// One per-chip step, and the furthest a chip goes either way (MHz).
pub const CHIP_STEP_MHZ: i16 = 10;
pub const CHIP_MAX_UP_MHZ: i16 = 40;
pub const CHIP_MAX_DOWN_MHZ: i16 = 40;
/// A chip under this share of its clock's hashrate has cores failing.
pub const WEAK_CHIP: f64 = 0.97;
/// A chip at this share or better may get more clock (`Max`).
pub const STRONG_CHIP: f64 = 0.985;
/// The per-chip rounds after a lock, at most.
pub const MAX_CHIP_ROUNDS: u8 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Manual,
    Default,
    Eco,
    Max,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Manual, Mode::Default, Mode::Eco, Mode::Max];

    /// For storage.
    pub fn code(self) -> u8 {
        match self {
            Mode::Manual => 0,
            Mode::Default => 1,
            Mode::Eco => 2,
            Mode::Max => 3,
        }
    }

    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.code() == c)
    }

    /// For the API.
    pub fn key(self) -> &'static str {
        match self {
            Mode::Manual => "manual",
            Mode::Default => "default",
            Mode::Eco => "eco",
            Mode::Max => "max",
        }
    }

    pub fn from_key(k: &[u8]) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key().as_bytes() == k)
    }
}

/// A clock and a core voltage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub mhz: f32,
    pub mv: u16,
}

/// What the board allows and how it runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    /// Where `Default` stays and `Eco` starts.
    pub defaults: Point,
    /// Where `Max` starts.
    pub start: Point,
    pub max_mhz: f32,
    pub min_mv: u16,
    pub max_mv: u16,
    /// Where the fans stop holding the chips (PID target plus a margin,
    /// under the overheat cut-off).
    pub chip_hot_c: f32,
    /// The fan PID's chip temperature target, 0 for none.
    pub fan_target_c: f32,
    pub vr_hot_c: f32,
    /// The board's input power limit.
    pub max_pin_w: f32,
    /// The lowest supply voltage the board runs at.
    pub min_vin: f32,
    /// GH/s one chip gives per MHz (its small cores / 1000).
    pub ghs_per_mhz: f64,
    pub chips: usize,
}

impl Board {
    fn floor_mhz(&self) -> f32 {
        (self.defaults.mhz - FLOOR_BELOW_MHZ).max(50.0)
    }

    fn trim_floor_mv(&self) -> u16 {
        self.defaults
            .mv
            .saturating_sub(TRIM_BELOW_MV)
            .max(self.min_mv)
    }

    /// Whether a stored point is one this board could have locked.
    pub fn allows(&self, p: Point) -> bool {
        p.mhz.is_finite()
            && (self.floor_mhz()..=self.max_mhz).contains(&p.mhz)
            && (self.trim_floor_mv()..=self.max_mv).contains(&p.mv)
    }
}

/// Where a climb stops, and what ends a measurement early.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Goal {
    chip_c: f32,
    /// Chip temperatures up to this are the fan PID holding its target
    /// (`f32::MIN` without a PID).
    held_c: f32,
    vr_c: f32,
    pin_w: f32,
    fan_pct: f32,
    hard_chip_c: f32,
    hard_vr_c: f32,
    hard_pin_w: f32,
    min_vin: f32,
    eco: bool,
}

fn goal(m: Mode, b: &Board) -> Option<Goal> {
    let (below_c, share, fan_pct) = match m {
        Mode::Manual | Mode::Default => return None,
        Mode::Eco => (3.0, 0.85, 80.0),
        Mode::Max => (1.0, 0.95, 97.0),
    };
    let pin_w = b.max_pin_w * share;
    let held_c = if b.fan_target_c > 0.0 {
        (b.fan_target_c + HELD_MARGIN_C).min(b.chip_hot_c - 1.0)
    } else {
        f32::MIN
    };
    let chip_c = (b.chip_hot_c - below_c).max(held_c);
    Some(Goal {
        chip_c,
        held_c,
        vr_c: b.vr_hot_c - below_c,
        pin_w,
        fan_pct,
        hard_chip_c: b.chip_hot_c.min(chip_c + 2.0),
        hard_vr_c: b.vr_hot_c.min(b.vr_hot_c - below_c + 2.0),
        hard_pin_w: (b.max_pin_w * 0.98).min(pin_w + b.max_pin_w * 0.05),
        min_vin: b.min_vin + VIN_MARGIN_V,
        eco: m == Mode::Eco,
    })
}

/// One second of readings.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample<'a> {
    pub now_ms: u64,
    /// Jobs are on the chips.
    pub working: bool,
    /// The hottest chip (or board) sensor.
    pub chip_c: Option<f32>,
    pub vr_c: Option<f32>,
    /// Input power, and the power out of the core regulator (the chips
    /// without the fans) where the regulator reports it.
    pub pin_w: Option<f32>,
    pub chip_w: Option<f32>,
    pub vin: Option<f32>,
    /// The fastest fan's duty in percent.
    pub fan_pct: Option<f32>,
    /// Each chip's hashrate, and its hardware errors at the same scale.
    pub chip_ghs: &'a [f64],
    pub chip_err_ghs: &'a [f64],
}

/// One chip over a window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChipStat {
    pub ghs: f64,
    pub err_pct: f64,
    /// Measured over what its clock should give (not J/TH).
    pub hash_ratio: f64,
}

/// A window's numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub ghs: f64,
    pub err_pct: f64,
    pub worst_chip_pct: f64,
    /// Measured over expected hashrate.
    pub hash_ratio: f64,
    pub tmax: f32,
    pub vrmax: f32,
    pub pmax: f32,
    /// Average power: the chips' own if the regulator reported most of
    /// the window, else the input's.
    pub pavg: f32,
    pub fan_avg: f32,
    pub chips: Vec<ChipStat>,
}

impl Window {
    /// Joules per terahash (huge without hashrate).
    pub fn j_per_th(&self) -> f64 {
        if self.ghs > 0.0 {
            f64::from(self.pavg) / (self.ghs / 1000.0)
        } else {
            1e9
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Stable,
    Errors,
    Thermal,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
struct Verdict {
    kind: Kind,
    w: Window,
}

struct Measure {
    start_ms: u64,
    warmup_ms: u64,
    window_ms: u64,
    watch: bool,
    max_err: f64,
    max_chip_err: f64,
    hot_since: Option<u64>,
    watts_since: Option<u64>,
    n: u32,
    chip_ghs: Vec<f64>,
    chip_err: Vec<f64>,
    chip_expected: Vec<f64>,
    tmax: f32,
    vrmax: f32,
    pmax: f32,
    psum: f64,
    pn: u32,
    csum: f64,
    cn: u32,
    fsum: f64,
    fn_: u32,
}

impl Measure {
    fn new(now_ms: u64, warmup_ms: u64, window_ms: u64, watch: bool, judge_chips: bool) -> Self {
        let (max_err, max_chip_err) = match (watch, judge_chips) {
            (true, _) => (WATCH_MAX_ERR_PCT, WATCH_WORST_CHIP_PCT),
            // the chips are judged one by one by the per-chip round
            (false, false) => (MAX_ERR_PCT, 100.0),
            (false, true) => (MAX_ERR_PCT, WORST_CHIP_PCT),
        };
        Self {
            start_ms: now_ms,
            warmup_ms,
            window_ms,
            watch,
            max_err,
            max_chip_err,
            hot_since: None,
            watts_since: None,
            n: 0,
            chip_ghs: Vec::new(),
            chip_err: Vec::new(),
            chip_expected: Vec::new(),
            tmax: f32::MIN,
            vrmax: f32::MIN,
            pmax: 0.0,
            psum: 0.0,
            pn: 0,
            csum: 0.0,
            cn: 0,
            fsum: 0.0,
            fn_: 0,
        }
    }

    /// Done so far, as a share (for the status).
    fn progress(&self, now_ms: u64) -> f32 {
        let total = (self.warmup_ms + self.window_ms).max(1);
        (now_ms.saturating_sub(self.start_ms) as f32 / total as f32).min(1.0)
    }

    fn window(&self) -> Window {
        let pct = |g: f64, e: f64| {
            if g + e > 0.0 {
                100.0 * e / (g + e)
            } else {
                0.0
            }
        };
        let n = f64::from(self.n.max(1));
        let chips: Vec<ChipStat> = (0..self.chip_ghs.len())
            .map(|i| {
                let g = self.chip_ghs[i] / n;
                let e = self.chip_err[i] / n;
                let x = self.chip_expected[i] / n;
                ChipStat {
                    ghs: g,
                    err_pct: pct(g, e),
                    hash_ratio: if x > 0.0 { g / x } else { 0.0 },
                }
            })
            .collect();
        let ghs: f64 = chips.iter().map(|c| c.ghs).sum();
        let err: f64 = self.chip_err.iter().sum::<f64>() / n;
        let expected: f64 = self.chip_expected.iter().sum::<f64>() / n;
        let pavg = if self.cn > self.pn / 2 && self.cn > 0 {
            (self.csum / f64::from(self.cn)) as f32
        } else if self.pn > 0 {
            (self.psum / f64::from(self.pn)) as f32
        } else {
            0.0
        };
        Window {
            ghs,
            err_pct: pct(ghs, err),
            worst_chip_pct: chips.iter().map(|c| c.err_pct).fold(0.0, f64::max),
            hash_ratio: if expected > 0.0 { ghs / expected } else { 0.0 },
            tmax: self.tmax,
            vrmax: self.vrmax,
            pmax: self.pmax,
            pavg,
            fan_avg: if self.fn_ > 0 {
                (self.fsum / f64::from(self.fn_)) as f32
            } else {
                0.0
            },
            chips,
        }
    }

    fn verdict(&self, kind: Kind) -> Option<Verdict> {
        Some(Verdict {
            kind,
            w: self.window(),
        })
    }

    /// `expected`: what each chip should give at the clock it runs.
    fn feed(&mut self, s: &Sample, g: &Goal, expected: &[f64]) -> Option<Verdict> {
        let now = s.now_ms;
        // limits hold with or without work
        let hot = s.chip_c.map_or(true, |t| t > g.hard_chip_c)
            || s.vr_c.map_or(true, |t| t > g.hard_vr_c);
        self.hot_since = if hot {
            self.hot_since.or(Some(now))
        } else {
            None
        };
        let watts =
            s.pin_w.is_some_and(|w| w > g.hard_pin_w) || s.vin.is_some_and(|v| v < g.min_vin);
        self.watts_since = if watts {
            self.watts_since.or(Some(now))
        } else {
            None
        };
        if self.hot_since.is_some_and(|t| now - t >= FAIL_MS) {
            return self.verdict(Kind::Thermal);
        }
        if self.watts_since.is_some_and(|t| now - t >= FAIL_MS) {
            return self.verdict(Kind::Power);
        }
        if let Some(t) = s.chip_c {
            self.tmax = self.tmax.max(t);
        }
        if let Some(t) = s.vr_c {
            self.vrmax = self.vrmax.max(t);
        }
        if let Some(w) = s.pin_w {
            self.pmax = self.pmax.max(w);
        }
        if !s.working {
            // no work is no hashrate, not a bad clock: start over
            let (hot, watts) = (self.hot_since, self.watts_since);
            let judge = self.max_chip_err < 100.0;
            *self = Measure::new(now, self.warmup_ms, self.window_ms, self.watch, judge);
            (self.hot_since, self.watts_since) = (hot, watts);
            return None;
        }
        let elapsed = now.saturating_sub(self.start_ms);
        if elapsed < self.warmup_ms {
            return None;
        }
        let chips = s.chip_ghs.len();
        if self.chip_ghs.len() != chips {
            self.chip_ghs = vec![0.0; chips];
            self.chip_err = vec![0.0; chips];
            self.chip_expected = vec![0.0; chips];
        }
        for i in 0..chips {
            self.chip_ghs[i] += s.chip_ghs[i];
            self.chip_err[i] += s.chip_err_ghs.get(i).copied().unwrap_or(0.0);
            self.chip_expected[i] += expected.get(i).copied().unwrap_or(0.0);
        }
        self.n += 1;
        if let Some(w) = s.pin_w {
            self.psum += f64::from(w);
            self.pn += 1;
        }
        if let Some(w) = s.chip_w.filter(|w| *w > 0.5) {
            self.csum += f64::from(w);
            self.cn += 1;
        }
        if let Some(f) = s.fan_pct {
            self.fsum += f64::from(f);
            self.fn_ += 1;
        }
        // errors this bad a minute in won't get better
        if elapsed >= self.warmup_ms + 60_000 {
            let w = self.window();
            if w.err_pct > self.max_err * 4.0 {
                return Some(Verdict {
                    kind: Kind::Errors,
                    w,
                });
            }
        }
        if elapsed < self.warmup_ms + self.window_ms {
            return None;
        }
        let w = self.window();
        let bad = w.err_pct > self.max_err
            || w.worst_chip_pct > self.max_chip_err
            || w.hash_ratio < MIN_HASH_RATIO;
        Some(Verdict {
            kind: if bad { Kind::Errors } else { Kind::Stable },
            w,
        })
    }
}

/// A move: the point to run and each chip's trim (MHz, chain order).
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub point: Point,
    pub trims: Vec<i16>,
}

/// A per-chip round in progress.
#[derive(Clone, Debug, PartialEq)]
struct Chips {
    round: u8,
    /// a chip that failed a step stays where it is
    frozen: Vec<bool>,
    /// each chip's change this round (0: none)
    changed: Vec<i16>,
    /// each chip's hashrate before the round
    before: Vec<f64>,
    /// no more raises: the board is at a limit
    no_raise: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    /// `Default`: nothing to do.
    Fixed,
    Climb,
    /// Lowering the voltage at `base`, which measured `ghs`.
    Trim {
        base: Point,
        ghs: f64,
        trimmed: bool,
    },
    /// Measuring the locked point before the chips, then rounds.
    Chips(Option<Chips>),
    Watch,
}

/// What the tuner is doing, for the API and the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub mode: Mode,
    pub phase: &'static str,
    /// The point it runs, or is moving to, and the trims.
    pub point: Point,
    pub trims: Vec<i16>,
    /// The point to resume at after a reboot, once there is one.
    pub locked: Option<Point>,
    /// What stopped the last climb or caused the last back-off.
    pub last: Option<&'static str>,
    /// The measurement under way, as a share.
    pub progress: f32,
    /// The last stable window.
    pub window: Option<Window>,
}

/// A lock as stored: the mode that found it, the point and the trims.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub mode: Mode,
    pub point: Point,
    pub trims: Vec<i16>,
}

pub struct Tuner {
    mode: Mode,
    board: Board,
    goal: Option<Goal>,
    phase: Phase,
    at: Point,
    trims: Vec<i16>,
    best: Option<(Point, f64)>,
    /// Eco: the lowest J/TH so far, and steps clearly worse since.
    best_jth: f64,
    worse: u8,
    /// Eco: the clock of the efficiency peak (lowest J/TH); a back-off climbs back to it.
    peak_mhz: Option<f32>,
    bumps: u8,
    /// The lowest clock that erred: never climbed to again.
    error_wall: Option<f32>,
    measure: Option<Measure>,
    /// Warm-up for the next measurement that isn't a move's.
    warmup_ms: u64,
    locked: Option<Point>,
    chips_done: bool,
    last: Option<&'static str>,
    window: Option<Window>,
    now_ms: u64,
}

impl Tuner {
    /// `saved` is the lock this mode found before a reboot, if any. The
    /// chips are taken to [`Tuner::start`]; the first `tick` measures
    /// there.
    pub fn new(mode: Mode, board: Board, saved: Option<Saved>) -> Self {
        let goal = goal(mode, &board);
        let saved = saved.filter(|s| goal.is_some() && s.mode == mode && board.allows(s.point));
        let zero = vec![0; board.chips];
        let (phase, at, trims) = match (mode, &saved) {
            (Mode::Manual | Mode::Default, _) => (Phase::Fixed, board.defaults, zero),
            (_, Some(s)) => {
                let mut t = s.trims.clone();
                t.resize(board.chips, 0);
                (Phase::Watch, s.point, clamp_trims(t, s.point, &board))
            }
            (Mode::Eco, None) => (Phase::Climb, board.defaults, zero),
            (Mode::Max, None) => (Phase::Climb, board.start, zero),
        };
        Self {
            mode,
            board,
            goal,
            phase,
            at,
            trims,
            best: None,
            best_jth: f64::MAX,
            worse: 0,
            peak_mhz: saved
                .as_ref()
                .filter(|_| mode == Mode::Eco)
                .map(|s| s.point.mhz),
            bumps: 0,
            error_wall: None,
            measure: None,
            warmup_ms: WARMUP_MS,
            locked: saved.as_ref().map(|s| s.point),
            chips_done: saved.is_some(),
            last: None,
            window: None,
            now_ms: 0,
        }
    }

    /// Where the chips should go first.
    pub fn start(&self) -> Move {
        self.current()
    }

    fn current(&self) -> Move {
        Move {
            point: self.at,
            trims: self.trims.clone(),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The lock to store, once there is one.
    pub fn saved(&self) -> Option<Saved> {
        Some(Saved {
            mode: self.mode,
            point: self.locked?,
            trims: self.trims.clone(),
        })
    }

    /// The chips were powered off and brought up again (a pause, a fault
    /// that cleared): the window in progress spans the gap, so measure
    /// again from scratch, warm-up included. The point stays.
    pub fn restarted(&mut self) {
        self.measure = None;
        self.warmup_ms = WARMUP_MS;
    }

    pub fn status(&self) -> Status {
        Status {
            mode: self.mode,
            phase: match self.phase {
                Phase::Fixed => "fixed",
                Phase::Climb => "climbing",
                Phase::Trim { .. } => "trimming voltage",
                Phase::Chips(_) => "tuning chips",
                Phase::Watch => "watching",
            },
            point: self.at,
            trims: self.trims.clone(),
            locked: self.locked,
            last: self.last,
            progress: self
                .measure
                .as_ref()
                .map_or(0.0, |m| m.progress(self.now_ms)),
            window: self.window.clone(),
        }
    }

    /// What each chip should give at the point and its trim.
    fn expected(&self) -> Vec<f64> {
        self.trims
            .iter()
            .map(|t| f64::from(self.at.mhz + f32::from(*t)) * self.board.ghs_per_mhz)
            .collect()
    }

    /// A second's readings. `Some` is a move to make now; the next
    /// measurement starts with it.
    pub fn tick(&mut self, s: &Sample) -> Option<Move> {
        self.now_ms = s.now_ms;
        let g = self.goal?;
        let watch = self.phase == Phase::Watch;
        let judge = !matches!(self.phase, Phase::Chips(_));
        let warmup = self.warmup_ms;
        let expected = self.expected();
        let m = self.measure.get_or_insert_with(|| {
            let window = if watch { WATCH_WINDOW_MS } else { WINDOW_MS };
            Measure::new(s.now_ms, warmup, window, watch, judge)
        });
        let v = m.feed(s, &g, &expected)?;
        self.measure = None;
        self.warmup_ms = 0;
        if v.kind == Kind::Stable {
            self.window = Some(v.w.clone());
        }
        let before = self.current();
        match self.phase.clone() {
            Phase::Fixed => {}
            Phase::Climb => self.climbed(v, &g),
            Phase::Trim { base, ghs, trimmed } => self.trimmed(v, base, ghs, trimmed),
            Phase::Chips(c) => self.chipped(v, c, &g),
            Phase::Watch => self.watched(v, &g),
        }
        let after = self.current();
        // a move, or a new phase on the same point, measures from scratch
        let (warmup, window, w, judge) = match self.phase {
            Phase::Watch => (TRIM_WARMUP_MS, WATCH_WINDOW_MS, true, true),
            Phase::Trim { .. } => (TRIM_WARMUP_MS, WINDOW_MS, false, true),
            Phase::Chips(_) => (TRIM_WARMUP_MS, WINDOW_MS, false, false),
            _ => (WARMUP_MS, WINDOW_MS, false, true),
        };
        if after != before {
            self.measure = Some(Measure::new(s.now_ms, warmup, window, w, judge));
            Some(after)
        } else {
            None
        }
    }

    fn climbed(&mut self, v: Verdict, g: &Goal) {
        let b = self.board;
        match v.kind {
            Kind::Stable => {
                let w = &v.w;
                let jth = w.j_per_th();
                let better = if g.eco {
                    jth < self.best_jth * (1.0 - EFF_MARGIN)
                } else {
                    self.best.map_or(true, |(_, best)| w.ghs > best)
                };
                if better {
                    self.best = Some((self.at, w.ghs));
                    self.best_jth = jth;
                    self.worse = 0;
                } else if g.eco && jth > self.best_jth * (1.0 + EFF_MARGIN) {
                    self.worse += 1;
                }
                self.bumps = 0;
                let up = self.at.mhz + STEP_MHZ;
                let stop = if w.tmax > g.chip_c || w.vrmax > g.vr_c || w.fan_avg > g.fan_pct {
                    Some("thermal")
                } else if w.pmax > g.pin_w {
                    Some("power")
                } else if g.eco && self.worse >= EFF_WORSE_STEPS {
                    Some("efficiency peak")
                } else if up > b.max_mhz {
                    Some("max clock")
                } else if self.error_wall.is_some_and(|wall| up >= wall) {
                    Some("errors")
                } else {
                    None
                };
                match stop {
                    Some(why) => {
                        self.last = Some(why);
                        self.trim_best();
                    }
                    None => self.at.mhz = up,
                }
            }
            Kind::Errors
                if !g.eco && self.bumps < MAX_MV_BUMPS && self.at.mv + MV_STEP <= b.max_mv =>
            {
                self.bumps += 1;
                self.at.mv += MV_STEP;
            }
            k => {
                if k == Kind::Errors {
                    self.wall_at(self.at.mhz);
                }
                self.last = Some(why(k));
                self.trim_best();
            }
        }
    }

    /// The climb is over: trim the voltage at its best point, or, if
    /// nothing was stable, climb again from two steps lower.
    fn trim_best(&mut self) {
        let b = self.board;
        let Some((base, ghs)) = self.best else {
            let lower = self.at.mhz - 2.0 * STEP_MHZ;
            self.bumps = 0;
            if lower < b.floor_mhz() {
                self.lock(Point {
                    mhz: b.floor_mhz(),
                    ..self.at
                });
            } else {
                self.at.mhz = lower;
            }
            return;
        };
        if self.mode == Mode::Eco {
            self.peak_mhz = Some(base.mhz);
        }
        if base.mv < b.trim_floor_mv() + MV_STEP {
            self.lock(base);
            return;
        }
        self.phase = Phase::Trim {
            base,
            ghs,
            trimmed: false,
        };
        self.at = Point {
            mv: base.mv - MV_STEP,
            ..base
        };
    }

    fn trimmed(&mut self, v: Verdict, mut base: Point, best: f64, mut trimmed: bool) {
        if v.kind == Kind::Stable && v.w.ghs >= best * 0.98 {
            base = self.at;
            trimmed = true;
            if base.mv >= self.board.trim_floor_mv() + MV_STEP {
                self.phase = Phase::Trim {
                    base,
                    ghs: best,
                    trimmed,
                };
                self.at.mv = base.mv - MV_STEP;
                return;
            }
        }
        // margin back only if the voltage came down
        if trimmed {
            base.mv = (base.mv + MV_STEP).min(self.board.max_mv);
        }
        self.lock(base);
    }

    /// The per-chip rounds: first a measurement of the lock itself, then
    /// rounds that move chips and judge them on the next window.
    fn chipped(&mut self, v: Verdict, c: Option<Chips>, g: &Goal) {
        let mut c = match c {
            Some(mut c) => {
                self.judge_chips(&v, &mut c);
                c.round += 1;
                c
            }
            None => {
                if v.kind != Kind::Stable {
                    // the lock itself fails: the watch backs it off
                    self.chips_done = true;
                    self.phase = Phase::Watch;
                    self.watched(v, g);
                    return;
                }
                Chips {
                    round: 0,
                    frozen: vec![false; self.trims.len()],
                    changed: vec![0; self.trims.len()],
                    before: v.w.chips.iter().map(|s| s.ghs).collect(),
                    no_raise: false,
                }
            }
        };
        let w = &v.w;
        if matches!(v.kind, Kind::Thermal | Kind::Power)
            || w.tmax > (g.chip_c - 1.0).max(g.held_c)
            || w.vrmax > g.vr_c - 1.0
            || w.fan_avg > g.fan_pct - 2.0
            || w.pmax > g.pin_w * 0.98
        {
            c.no_raise = true;
        }
        if c.round >= MAX_CHIP_ROUNDS || !self.plan_chips(&v.w, &mut c) {
            self.chips_done = true;
            self.phase = Phase::Watch;
            return;
        }
        self.phase = Phase::Chips(Some(c));
    }

    /// Picks this round's changes; false if there are none.
    fn plan_chips(&mut self, w: &Window, c: &mut Chips) -> bool {
        let raise = self.mode == Mode::Max && !c.no_raise;
        let mut any = false;
        for i in 0..self.trims.len() {
            c.changed[i] = 0;
            let Some(s) = w.chips.get(i) else { continue };
            if c.frozen[i] {
                continue;
            }
            let t = self.trims[i];
            let weak = s.hash_ratio < WEAK_CHIP || s.err_pct > WORST_CHIP_PCT;
            let step = if weak {
                (t - CHIP_STEP_MHZ >= -CHIP_MAX_DOWN_MHZ).then_some(-CHIP_STEP_MHZ)
            } else if raise
                && s.hash_ratio >= STRONG_CHIP
                && s.err_pct < MAX_ERR_PCT
                && t + CHIP_STEP_MHZ <= CHIP_MAX_UP_MHZ
                && self.at.mhz + f32::from(t + CHIP_STEP_MHZ) <= self.board.max_mhz
            {
                Some(CHIP_STEP_MHZ)
            } else {
                None
            };
            if let Some(d) = step {
                c.changed[i] = d;
                self.trims[i] = t + d;
                any = true;
            }
        }
        any
    }

    fn judge_chips(&mut self, v: &Verdict, c: &mut Chips) {
        let limit = matches!(v.kind, Kind::Thermal | Kind::Power);
        let nominal = f64::from(CHIP_STEP_MHZ) * self.board.ghs_per_mhz;
        // a lowered chip may give back this share of what the cut predicts
        let give = if self.mode == Mode::Eco { 0.5 } else { 0.25 };
        let mut failed = 0;
        for i in 0..self.trims.len() {
            let d = c.changed[i];
            if d == 0 {
                continue;
            }
            let s = v.w.chips.get(i).copied().unwrap_or_default();
            let before = c.before.get(i).copied().unwrap_or(0.0);
            let bad = if d > 0 {
                limit || s.err_pct > WORST_CHIP_PCT || s.ghs < before + 0.5 * nominal
            } else {
                // without a full window there is nothing to judge a cut on
                s.ghs <= 0.0 || s.ghs < before - give * nominal
            };
            if bad {
                self.trims[i] -= d;
                c.frozen[i] = true;
                failed += 1;
            } else if let Some(b) = c.before.get_mut(i) {
                *b = s.ghs;
            }
        }
        if v.kind == Kind::Errors && failed == 0 {
            // the total failed without any one chip standing out: undo the
            // raises of the round
            for i in 0..self.trims.len() {
                if c.changed[i] > 0 {
                    self.trims[i] -= c.changed[i];
                    c.frozen[i] = true;
                }
            }
            c.no_raise = true;
        }
        if limit {
            c.no_raise = true;
        }
    }

    fn watched(&mut self, v: Verdict, g: &Goal) {
        let b = self.board;
        let w = &v.w;
        match v.kind {
            Kind::Stable => {
                // a raised chip that went slow wastes its extra clock
                let slow = (0..self.trims.len()).find(|&i| {
                    self.trims[i] > 0 && w.chips.get(i).is_some_and(|c| c.hash_ratio < WEAK_CHIP)
                });
                if let Some(i) = slow {
                    self.trims[i] = (self.trims[i] - CHIP_STEP_MHZ).max(0);
                    self.last = Some("slow chip");
                    return;
                }
                let up = self.at.mhz + STEP_MHZ;
                // power grows about with the clock: a step up has to fit
                let step_w = w.pmax * STEP_MHZ / self.at.mhz;
                let room = w.tmax < (g.chip_c - 2.0).max(g.held_c)
                    && w.vrmax < g.vr_c - 2.0
                    && w.fan_avg < g.fan_pct - 5.0
                    && w.pmax + step_w < g.pin_w
                    && up + f32::from(self.trims.iter().copied().max().unwrap_or(0).max(0))
                        <= b.max_mhz
                    && self.error_wall.map_or(true, |wall| up < wall);
                if !room {
                    return;
                }
                if g.eco {
                    // eco only climbs back to its efficiency peak
                    if self.peak_mhz.is_some_and(|p| up <= p) {
                        self.lock(Point { mhz: up, ..self.at });
                    }
                    return;
                }
                // a new climb, and the chips again after it: trims found
                // at one clock say little about the next
                self.phase = Phase::Climb;
                self.best = Some((self.at, w.ghs));
                self.bumps = 0;
                self.at.mhz = up;
                self.trims.iter_mut().for_each(|t| *t = 0);
                self.chips_done = false;
            }
            k => {
                if k == Kind::Errors {
                    // a raised chip is the likely cause, not the chain
                    let raised =
                        (0..self.trims.len())
                            .filter(|&i| self.trims[i] > 0)
                            .max_by(|&a, &b| {
                                let e = |i: usize| w.chips.get(i).map_or(0.0, |c| c.err_pct);
                                e(a).total_cmp(&e(b))
                            });
                    if let Some(i) = raised {
                        self.trims[i] = (self.trims[i] - CHIP_STEP_MHZ).max(0);
                        self.last = Some("chip errors");
                        return;
                    }
                    self.wall_at(self.at.mhz);
                }
                self.last = Some(why(k));
                let down = (self.at.mhz - STEP_MHZ).max(b.floor_mhz());
                self.lock(Point {
                    mhz: down,
                    ..self.at
                });
            }
        }
    }

    fn wall_at(&mut self, mhz: f32) {
        self.error_wall = Some(self.error_wall.map_or(mhz, |w| w.min(mhz)));
    }

    /// Settles on `p`: the chips next if they were not tuned yet, else the
    /// watch.
    fn lock(&mut self, p: Point) {
        self.best = None;
        self.best_jth = f64::MAX;
        self.worse = 0;
        self.locked = Some(p);
        self.at = p;
        self.trims = clamp_trims(core::mem::take(&mut self.trims), p, &self.board);
        self.phase = if self.chips_done || self.board.chips < 2 {
            Phase::Watch
        } else {
            Phase::Chips(None)
        };
    }
}

/// No trim takes a chip past the board's clock limit.
fn clamp_trims(mut t: Vec<i16>, p: Point, b: &Board) -> Vec<i16> {
    let room = (b.max_mhz - p.mhz).max(0.0) as i16;
    for x in t.iter_mut() {
        *x = (*x).clamp(-CHIP_MAX_DOWN_MHZ, CHIP_MAX_UP_MHZ.min(room));
    }
    t
}

fn why(k: Kind) -> &'static str {
    match k {
        Kind::Stable => "stable",
        Kind::Errors => "errors",
        Kind::Thermal => "thermal",
        Kind::Power => "power",
    }
}

/// A lock as text for the config: "mode,kHz,mV,trim,trim,...".
pub fn encode_saved(s: &Saved) -> String {
    let khz = (f64::from(s.point.mhz) * 1000.0).round() as u32;
    let mut out = format!("{},{},{}", s.mode.code(), khz, s.point.mv);
    for t in &s.trims {
        out.push_str(&format!(",{t}"));
    }
    out
}

/// `None` for anything `encode_saved` didn't write. Whether the point
/// suits the board is `Tuner::new`'s check.
pub fn decode_saved(b: &[u8]) -> Option<Saved> {
    let s = core::str::from_utf8(b).ok()?;
    let mut it = s.split(',');
    let mode = Mode::from_code(it.next()?.parse().ok()?)?;
    let khz: u32 = it.next()?.parse().ok()?;
    let mv: u16 = it.next()?.parse().ok()?;
    let trims = it
        .map(|t| t.parse::<i16>().ok())
        .collect::<Option<Vec<_>>>()?;
    Some(Saved {
        mode,
        point: Point {
            mhz: khz as f32 / 1000.0,
            mv,
        },
        trims,
    })
}

#[cfg(test)]
mod tests;
