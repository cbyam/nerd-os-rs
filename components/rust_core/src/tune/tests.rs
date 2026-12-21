//! The tuner on a simulated NerdQAxe++ rev6 (lode's bench, with chips that
//! each have their own limit).

use super::*;

const B: Board = Board {
    defaults: Point {
        mhz: 600.0,
        mv: 1150,
    },
    start: Point {
        mhz: 700.0,
        mv: 1180,
    },
    max_mhz: 800.0,
    min_mv: 1050,
    max_mv: 1400,
    chip_hot_c: 67.0,
    fan_target_c: 0.0,
    vr_hot_c: 67.0,
    max_pin_w: 100.0,
    min_vin: 11.0,
    ghs_per_mhz: 2.04,
    chips: 4,
};

/// Heat, power and fan duty rise with the clock, the way the rev6 measured
/// them: 63.5 °C, 79 W and 60 % fans at 600 MHz; 66.2 °C, 94 W and 95 %
/// at 700. Each chip loses cores above its own limit: 1.5 % of its
/// hashrate and 0.5 % errors per 10 MHz over it.
struct Bench {
    now: u64,
    t: Tuner,
    at: Move,
    /// Each chip's clock limit.
    limits: [f32; 4],
    /// Extra errors in percent at a point, on every chip.
    errors: fn(Point) -> f64,
    /// Added to every temperature: the room.
    room: f32,
    work: bool,
    moves: Vec<Move>,
    /// A fan PID's target: the chips sit there (give or take its
    /// wobble) until the fans run out.
    pid: Option<f32>,
}

impl Bench {
    fn new(m: Mode, saved: Option<Saved>) -> Self {
        Self::on(m, B, saved)
    }

    fn on(m: Mode, board: Board, saved: Option<Saved>) -> Self {
        let pid = (board.fan_target_c > 0.0).then_some(board.fan_target_c);
        let t = Tuner::new(m, board, saved);
        let at = t.start();
        Self {
            now: 0,
            t,
            at,
            limits: [900.0; 4],
            errors: |_| 0.0,
            room: 0.0,
            work: true,
            moves: Vec::new(),
            pid,
        }
    }

    fn mhz(&self) -> f32 {
        self.at.point.mhz
    }

    fn chip_c(&self) -> f32 {
        let free = 63.5 + (self.mhz() - 600.0) * 0.027 + self.room;
        match self.pid {
            // ±0.15 °C of PID wobble; past full fans the heat shows
            Some(t) => {
                let wobble = if (self.now / 7000) % 2 == 0 {
                    0.15
                } else {
                    -0.15
                };
                t + wobble + (self.free_fan_pct() - 100.0).max(0.0) / 10.0
            }
            None => free,
        }
    }

    fn pin_w(&self) -> f32 {
        // the voltage counts squared (93 W at 700 MHz / 1180 mV)
        let v = f32::from(self.at.point.mv) / 1180.0;
        (79.0 + (self.mhz() - 600.0) * 0.15) * v * v
    }

    fn free_fan_pct(&self) -> f32 {
        60.0 + (self.mhz() - 600.0) * 0.35 + self.room * 3.0
    }

    fn fan_pct(&self) -> f32 {
        self.free_fan_pct().clamp(20.0, 100.0)
    }

    /// (hashrate, errors) of chip `i`.
    fn chip(&self, i: usize) -> (f64, f64) {
        let f = self.mhz() + f32::from(self.at.trims[i]);
        let over = f64::from((f - self.limits[i]).max(0.0)) / 10.0;
        let eff = (1.0 - 0.015 * over).max(0.0);
        let ghs = f64::from(f) * B.ghs_per_mhz * eff;
        let e = 0.2 + 0.5 * over + (self.errors)(self.at.point);
        (ghs, ghs * e / (100.0 - e))
    }

    fn second(&mut self) -> Option<Move> {
        self.now += 1000;
        let (g, e): (Vec<f64>, Vec<f64>) = (0..4).map(|i| self.chip(i)).unzip();
        let s = Sample {
            now_ms: self.now,
            working: self.work,
            chip_c: Some(self.chip_c()),
            vr_c: Some(self.chip_c() - 10.0),
            pin_w: Some(self.pin_w()),
            chip_w: Some(self.pin_w() - 10.0),
            vin: Some(12.0),
            fan_pct: Some(self.fan_pct()),
            chip_ghs: &g,
            chip_err_ghs: &e,
        };
        let m = self.t.tick(&s)?;
        self.at = m.clone();
        self.moves.push(m.clone());
        Some(m)
    }

    fn run(&mut self, secs: u64) {
        for _ in 0..secs {
            self.second();
        }
    }
}

fn saved(m: Mode, mhz: f32, mv: u16, trims: &[i16]) -> Option<Saved> {
    Some(Saved {
        mode: m,
        point: Point { mhz, mv },
        trims: trims.to_vec(),
    })
}

#[test]
fn default_never_moves() {
    let mut b = Bench::new(Mode::Default, saved(Mode::Default, 700.0, 1180, &[]));
    assert_eq!(
        b.t.start().point,
        B.defaults,
        "a saved point means nothing to default"
    );
    b.room = 20.0;
    b.run(3600);
    assert!(b.moves.is_empty());
    assert_eq!(b.t.status().phase, "fixed");
}

#[test]
fn max_starts_at_the_manual_point_and_stops_short_of_full_fans() {
    let mut b = Bench::new(Mode::Max, None);
    assert_eq!(b.t.start().point, B.start);
    b.run(6 * 3600);
    let s = b.t.status();
    assert_eq!(s.phase, "watching");
    assert_eq!(s.last, Some("thermal"));
    // 712.5 MHz runs the fans at 99 %, over the 97 % goal: the climb ends
    // at its first step, and the voltage trims while the hashrate holds
    let locked = s.locked.unwrap();
    assert_eq!(locked.mhz, 700.0);
    assert!(locked.mv < 1180 && locked.mv >= 1110, "{locked:?}");
    assert!(b.fan_pct() <= 97.0 && b.chip_c() < B.chip_hot_c);
}

#[test]
fn eco_stops_at_the_efficiency_peak_without_adding_voltage() {
    let mut b = Bench::new(Mode::Eco, None);
    assert_eq!(b.t.start().point, B.defaults);
    // past 625 MHz every step costs more watts than it brings hashes
    b.limits = [625.0; 4];
    b.room = -10.0; // cold: heat isn't what stops it
    b.run(8 * 3600);
    let s = b.t.status();
    assert_eq!(s.phase, "watching");
    assert_eq!(s.last, Some("efficiency peak"));
    assert!(
        b.moves.iter().all(|m| m.point.mv <= 1150),
        "no voltage bumps: {:?}",
        b.moves
    );
    let locked = s.locked.unwrap();
    assert!(locked.mhz <= 637.5, "{locked:?}");
    assert!(locked.mv < 1150, "{locked:?}");
}

/// The rev7: its fan PID holds the chips at 65 °C, 5 °C under the 70 °C
/// overheat cut-off, so the hot limit is 67 °C.
const REV7: Board = Board {
    chip_hot_c: 67.0,
    fan_target_c: 65.0,
    ..B
};

#[test]
fn a_pid_target_is_not_a_thermal_limit() {
    let g = goal(Mode::Eco, &REV7).unwrap();
    assert_eq!(
        g.chip_c, 66.0,
        "1 °C over the target, not 3 °C under the limit"
    );
    assert!(g.hard_chip_c > g.chip_c && g.hard_chip_c <= REV7.chip_hot_c);
    // without a PID, or with one well under the limit, nothing changes
    assert_eq!(goal(Mode::Eco, &B).unwrap().chip_c, 64.0);
    let low = Board {
        fan_target_c: 55.0,
        ..REV7
    };
    assert_eq!(goal(Mode::Eco, &low).unwrap().chip_c, 64.0);
    assert_eq!(goal(Mode::Max, &REV7).unwrap().chip_c, 66.0);
}

#[test]
fn eco_climbs_while_a_pid_holds_the_chips_at_its_target() {
    let mut b = Bench::on(Mode::Eco, REV7, None);
    b.room = -5.0; // fans at 45 % at 600 MHz: room to climb
    b.run(8 * 3600);
    let s = b.t.status();
    assert_eq!(s.phase, "watching");
    // the bench's J/TH rises with the clock from 600 MHz: Eco measures two
    // clearly worse steps past it and comes back, instead of stopping at
    // its first step for being at the PID's target
    assert_eq!(s.last, Some("efficiency peak"), "{:?}", b.moves.last());
    assert!(
        b.moves.iter().any(|m| m.point.mhz >= 625.0),
        "{:?}",
        b.moves
    );
    assert_eq!(s.locked.unwrap().mhz, B.defaults.mhz);
}

#[test]
fn max_stops_where_a_pid_runs_out_of_fan() {
    let mut b = Bench::on(Mode::Max, REV7, None);
    b.room = -5.0;
    b.run(8 * 3600);
    let s = b.t.status();
    assert_eq!(s.last, Some("thermal"), "{:?}", b.moves.last());
    // 97 % of the fans is about 720 MHz here
    let locked = s.locked.unwrap();
    assert!(locked.mhz >= 700.0 && locked.mhz <= 725.0, "{locked:?}");
    assert!(b.fan_pct() <= 97.0 && b.chip_c() < REV7.chip_hot_c);
}

#[test]
fn errors_get_voltage_first_then_end_the_climb() {
    let mut b = Bench::new(Mode::Max, None);
    b.room = -10.0;
    b.errors = |p| if p.mhz > 687.5 { 3.0 } else { 0.0 };
    b.run(8 * 3600);
    let s = b.t.status();
    assert!(
        b.moves
            .iter()
            .any(|m| m.point.mhz == 700.0 && m.point.mv > 1180),
        "voltage bumps at the erring clock first: {:?}",
        b.moves
    );
    // the clock that erred with all four bumps is a wall
    let tries = b.moves.iter().filter(|m| m.point.mhz == 700.0).count();
    assert_eq!(s.locked.unwrap().mhz, 687.5);
    b.run(8 * 3600);
    assert_eq!(
        b.moves.iter().filter(|m| m.point.mhz >= 700.0).count(),
        tries,
        "{:?}",
        b.moves
    );
    assert!(b.moves.iter().all(|m| m.point.mhz <= 700.0));
}

#[test]
fn a_weak_chip_goes_down_and_strong_ones_go_up() {
    let mut b = Bench::new(Mode::Max, None);
    // chip 4 loses cores above 680 MHz, the others hold to 720
    b.limits = [720.0, 720.0, 720.0, 680.0];
    b.room = -20.0;
    // fans and heat as a cold room gives them, so 700 has room on fans,
    // and a clock wall at 712.5 ends the chain's climb
    b.errors = |p| if p.mhz > 700.0 { 3.0 } else { 0.0 };
    b.run(12 * 3600);
    let s = b.t.status();
    assert_eq!(s.phase, "watching", "{s:?}");
    assert_eq!(s.locked.unwrap().mhz, 700.0, "{s:?}");
    let t = &s.trims;
    // chip 4 came down to its limit, the others went up to theirs
    assert!((-20..=-10).contains(&t[3]), "{t:?}");
    for i in 0..3 {
        assert!((10..=20).contains(&t[i]), "{t:?}");
    }
    // each chip ends at or under its own limit plus one step
    for i in 0..4 {
        assert!(700.0 + f32::from(t[i]) <= b.limits[i] + 10.0, "{t:?}");
    }
}

#[test]
fn eco_lowers_a_weak_chip_but_raises_none() {
    let mut b = Bench::new(Mode::Eco, None);
    b.limits = [800.0, 800.0, 800.0, 570.0];
    b.room = -10.0;
    // fixed clock: the efficiency peak is the start
    b.errors = |p| if p.mhz > 600.0 { 5.0 } else { 0.0 };
    b.run(10 * 3600);
    let t = b.t.status().trims;
    assert!(t[3] < 0, "{t:?}");
    assert!(t[..3].iter().all(|x| *x == 0), "{t:?}");
}

#[test]
fn a_warm_afternoon_backs_off_and_the_night_climbs_back() {
    let mut b = Bench::new(Mode::Max, saved(Mode::Max, 700.0, 1170, &[0, 0, 0, 0]));
    assert_eq!(
        b.t.start().point,
        Point {
            mhz: 700.0,
            mv: 1170
        },
        "resumes the lock"
    );
    b.room = -2.0;
    b.run(1800);
    assert!(b.moves.is_empty(), "a lock that holds stays: {:?}", b.moves);
    // the room warms 4 °C: 68 °C is over the limit, so back off within
    // seconds, well before the overheat cut-off
    b.room = 2.0;
    b.run(15);
    assert_eq!(b.mhz(), 687.5);
    assert_eq!(b.t.status().last, Some("thermal"));
    // night: much cooler, so a whole watch window with room to spare
    b.room = -12.0;
    b.run(3 * 3600);
    assert!(b.mhz() > 700.0, "{:?}", b.at);
}

#[test]
fn a_raised_chip_that_starts_erring_comes_down_first() {
    let mut b = Bench::new(Mode::Max, saved(Mode::Max, 700.0, 1180, &[20, 0, 0, 0]));
    b.room = -2.0;
    // chip 1 lost its headroom (a warmer day for it alone)
    b.limits = [690.0, 800.0, 800.0, 800.0];
    b.run(15 * 60);
    assert_eq!(b.mhz(), 700.0, "the chain stays");
    assert_eq!(b.at.trims[0], 10, "{:?}", b.at);
    assert!(matches!(
        b.t.status().last,
        Some("slow chip" | "chip errors")
    ));
}

#[test]
fn no_work_is_not_a_bad_clock() {
    let mut b = Bench::new(Mode::Max, saved(Mode::Max, 700.0, 1170, &[]));
    b.work = false;
    b.run(3600);
    assert!(b.moves.is_empty());
}

#[test]
fn a_silent_sensor_backs_off() {
    let mut t = Tuner::new(Mode::Max, B, saved(Mode::Max, 700.0, 1170, &[]));
    let ghs = [1428.0; 4];
    let err = [3.0; 4];
    let mut moved = None;
    for i in 1..=12 {
        let s = Sample {
            now_ms: i * 1000,
            working: true,
            chip_c: None,
            vr_c: Some(50.0),
            pin_w: Some(94.0),
            vin: Some(12.0),
            chip_ghs: &ghs,
            chip_err_ghs: &err,
            ..Sample::default()
        };
        moved = moved.or(t.tick(&s));
    }
    assert_eq!(moved.map(|m| m.point.mhz), Some(687.5));
}

#[test]
fn a_sagging_supply_backs_off() {
    let mut t = Tuner::new(Mode::Max, B, saved(Mode::Max, 700.0, 1170, &[]));
    let ghs = [1428.0; 4];
    let err = [0.0; 4];
    let mut moved = None;
    for i in 1..=12 {
        let s = Sample {
            now_ms: i * 1000,
            working: true,
            chip_c: Some(60.0),
            vr_c: Some(50.0),
            pin_w: Some(90.0),
            vin: Some(11.1),
            chip_ghs: &ghs,
            chip_err_ghs: &err,
            ..Sample::default()
        };
        moved = moved.or(t.tick(&s));
    }
    assert_eq!(t.status().last, Some("power"));
    assert_eq!(moved.map(|m| m.point.mhz), Some(687.5));
}

#[test]
fn a_restart_starts_the_measurement_over() {
    let ghs = [1290.0; 4];
    let err = [0.0; 4];
    let at = |now_ms: u64| Sample {
        now_ms,
        working: true,
        chip_c: Some(55.0),
        vr_c: Some(45.0),
        pin_w: Some(70.0),
        vin: Some(12.0),
        fan_pct: Some(50.0),
        chip_ghs: &ghs,
        chip_err_ghs: &err,
        ..Sample::default()
    };
    for restart in [false, true] {
        let mut t = Tuner::new(Mode::Max, B, saved(Mode::Max, 637.5, 1160, &[]));
        for i in 1..=200 {
            assert_eq!(t.tick(&at(i * 1000)), None);
        }
        if restart {
            t.restarted();
        }
        let first = t.tick(&at(800_000));
        if restart {
            assert_eq!(first, None);
            for i in 801..(800 + WARMUP_MS / 1000) {
                assert_eq!(t.tick(&at(i * 1000)), None, "warming up at {i} s");
            }
        } else {
            assert!(first.is_some(), "the stale window would judge at once");
        }
    }
}

#[test]
fn a_saved_point_outside_the_board_or_of_another_mode_is_ignored() {
    let t = Tuner::new(Mode::Max, B, saved(Mode::Max, 950.0, 1180, &[]));
    assert_eq!(t.start().point, B.start);
    let t = Tuner::new(Mode::Max, B, saved(Mode::Max, 700.0, 1500, &[]));
    assert_eq!(t.start().point, B.start);
    let t = Tuner::new(Mode::Max, B, saved(Mode::Eco, 650.0, 1150, &[]));
    assert_eq!(t.start().point, B.start);
}

#[test]
fn saved_trims_are_kept_and_limited() {
    let t = Tuner::new(Mode::Max, B, saved(Mode::Max, 780.0, 1180, &[30, -10]));
    let m = t.start();
    assert_eq!(
        m.trims,
        [20, -10, 0, 0],
        "no chip past 800 MHz, short lists padded"
    );
}

#[test]
fn a_saved_lock_round_trips() {
    let s = Saved {
        mode: Mode::Max,
        point: Point {
            mhz: 712.5,
            mv: 1170,
        },
        trims: vec![10, 0, -20, 0],
    };
    let txt = encode_saved(&s);
    assert_eq!(txt, "3,712500,1170,10,0,-20,0");
    assert_eq!(decode_saved(txt.as_bytes()), Some(s));
    assert_eq!(decode_saved(b"3,712500"), None);
    assert_eq!(decode_saved(b"9,712500,1170"), None);
    assert_eq!(decode_saved(b"3,712500,1170,x"), None);
}

#[test]
fn modes_have_stable_codes_and_keys() {
    for m in Mode::ALL {
        assert_eq!(Mode::from_code(m.code()), Some(m));
        assert_eq!(Mode::from_key(m.key().as_bytes()), Some(m));
    }
    assert_eq!(Mode::from_key(b"turbo"), None);
}
