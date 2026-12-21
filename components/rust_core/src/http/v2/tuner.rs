//! `GET /api/v2/tuner`: what the tuner is doing (`tune/`).
//!
//! `mode` is always there; the rest only while a mode other than `manual`
//! runs: `phase` ("fixed", "climbing", "trimming voltage", "tuning chips",
//! "watching"), the point it runs (`frequency` MHz, `coreVoltage` mV) and
//! `chipTrims`, the `locked` point (null before the first lock), `last`
//! (what ended the last climb or caused the last back-off, or null),
//! `progress` of the measurement under way (0 to 1), and `window`, the last
//! stable measurement: hashrate, errors, hashRatio (hashrate over what the
//! clocks should give), J/TH, maxima and a line per chip.

use crate::http::json::Obj;
use crate::http::reply::{send_doc, set_json};
use crate::idf::httpd::Request;
use crate::idf::EspErr;
use crate::tune::{Point, Status, Window};
use crate::util::ajson::{Json, Num};

fn text(s: &str) -> Json {
    Json::Str(s.as_bytes().to_vec())
}

fn point(p: Point) -> Obj {
    let mut o = Obj::new();
    o.float("frequency", p.mhz)
        .uint("coreVoltage", u64::from(p.mv));
    o
}

fn window(w: &Window) -> Obj {
    let mut o = Obj::new();
    o.double("hashRate", w.ghs)
        .double("errorPct", w.err_pct)
        .double("worstChipErrorPct", w.worst_chip_pct)
        .double("hashRatio", w.hash_ratio)
        .double("jPerTh", w.j_per_th())
        .float("power", w.pavg)
        .float("maxPower", w.pmax)
        .float("maxAsicTemp", w.tmax)
        .float("maxVrTemp", w.vrmax)
        .float("fanAvg", w.fan_avg);
    let chips = w
        .chips
        .iter()
        .map(|c| {
            let mut o = Obj::new();
            o.double("hashRate", c.ghs)
                .double("errorPct", c.err_pct)
                .double("hashRatio", c.hash_ratio);
            o.into()
        })
        .collect();
    o.arr("chips", chips);
    o
}

pub fn tuner_doc(mode: &str, s: Option<&Status>) -> Json {
    let mut d = Obj::new();
    d.set("mode", text(mode));
    if let Some(s) = s {
        d.set("phase", text(s.phase))
            .obj("point", point(s.point))
            .arr(
                "chipTrims",
                s.trims
                    .iter()
                    .map(|t| Json::Num(Num::I(i64::from(*t))))
                    .collect(),
            )
            .set("locked", s.locked.map_or(Json::Null, |p| point(p).into()))
            .set("last", s.last.map_or(Json::Null, text))
            .float("progress", s.progress)
            .set(
                "window",
                s.window.as_ref().map_or(Json::Null, |w| window(w).into()),
            );
    }
    d.into()
}

pub(crate) fn get(req: &mut Request) -> EspErr {
    set_json(req);
    let mode = crate::tune::task::mode();
    let status = crate::tune::task::status();
    send_doc(req, tuner_doc(mode.key(), status.as_ref()))
}
