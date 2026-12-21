//! How fast each pool works, for the operator: how long it takes to answer
//! a share, when it last accepted one, when it last moved to a new block,
//! and (with two pools on the same chain) how far it trails the other pool
//! on new blocks.
//!
//! A new block is a job at a higher BIP 34 height than the pool sent before
//! on this connection (only jobs of the chain the pool mostly mines count:
//! `chain_guard.rs`). The first job of a connection only sets the height:
//! its block came before the connection, so neither its time nor a lag is
//! known.
//!
//! The lag is AxeForge's: there is no exact time a block was found, so a
//! pool is measured against the other one. The pool that sends the new
//! height first gets a lag of 0, the other the time between the two. With
//! one pool, or pools on different chains, there is no lag.
//!
//! Averages are exponential (weight [`WEIGHT`] for the newest value), the
//! first value taken as is. Sans-IO: every call takes the time in µs.

/// The newest value's weight in an average.
pub const WEIGHT: f64 = 0.125;
/// A share answered later than this is a reply to an old connection or a
/// stalled pool, not a response time.
pub const MAX_RESPONSE_US: u64 = 60_000_000;
/// The same height this much later is not the same moment: a pool that
/// was down or behind for minutes, not a lag.
pub const MAX_LAG_US: u64 = 120_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoolTiming {
    /// share response time: average and newest (µs), and how many
    pub response_avg_us: f64,
    pub response_last_us: u64,
    pub responses: u32,
    /// when the last share was accepted (µs, 0: none yet)
    pub accepted_us: u64,
    /// the highest height of this connection, and when it arrived (0: the
    /// first job, its block came before the connection)
    pub height: u32,
    pub height_us: u64,
    /// the lag behind the other pool on new blocks: average and newest
    /// (µs), and how many blocks both pools sent
    pub lag_avg_us: f64,
    pub lag_last_us: u64,
    pub lags: u32,
}

fn average(avg: f64, n: u32, v: u64) -> f64 {
    if n == 0 {
        v as f64
    } else {
        avg + (v as f64 - avg) * WEIGHT
    }
}

impl PoolTiming {
    fn lag(&mut self, us: u64) {
        self.lag_avg_us = average(self.lag_avg_us, self.lags, us);
        self.lag_last_us = us;
        self.lags = self.lags.saturating_add(1);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timing {
    p: [PoolTiming; 2],
}

fn index(pool: i32) -> Option<usize> {
    (0..2).contains(&pool).then_some(pool as usize)
}

impl Timing {
    pub fn pool(&self, pool: i32) -> PoolTiming {
        index(pool).map_or_else(PoolTiming::default, |i| self.p[i])
    }

    /// A share of `pool` was answered `us` after it was sent.
    pub fn response(&mut self, pool: i32, us: u64) {
        let Some(i) = index(pool) else { return };
        if us > MAX_RESPONSE_US {
            return;
        }
        let p = &mut self.p[i];
        p.response_avg_us = average(p.response_avg_us, p.responses, us);
        p.response_last_us = us;
        p.responses = p.responses.saturating_add(1);
    }

    pub fn accepted(&mut self, pool: i32, now_us: u64) {
        if let Some(i) = index(pool) {
            self.p[i].accepted_us = now_us;
        }
    }

    /// A job of `pool` at `height` (one of its chain) arrived.
    pub fn job_height(&mut self, pool: i32, height: u32, now_us: u64) {
        let Some(i) = index(pool) else { return };
        let (me, other) = (self.p[i], self.p[1 - i]);
        if height <= me.height {
            return;
        }
        let first = me.height == 0;
        self.p[i].height = height;
        self.p[i].height_us = if first { 0 } else { now_us };
        if first {
            return;
        }
        // the other pool sent this height first (and saw it change itself)
        if other.height == height && other.height_us > 0 {
            let lag = now_us.saturating_sub(other.height_us);
            if lag <= MAX_LAG_US {
                self.p[i].lag(lag);
                self.p[1 - i].lag(0);
            }
        }
    }

    /// A new connection of `pool`: its heights start over; the response
    /// times, the last accepted share and the lags are kept.
    pub fn connection(&mut self, pool: i32) {
        if let Some(i) = index(pool) {
            self.p[i].height = 0;
            self.p[i].height_us = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    #[test]
    fn response_times_average_and_old_replies_are_ignored() {
        let mut t = Timing::default();
        t.response(0, 40_000);
        assert_eq!(t.pool(0).response_avg_us, 40_000.0);
        t.response(0, 120_000);
        let p = t.pool(0);
        assert_eq!(
            (p.response_avg_us, p.response_last_us, p.responses),
            (50_000.0, 120_000, 2)
        );
        t.response(0, MAX_RESPONSE_US + 1);
        assert_eq!(t.pool(0).responses, 2);
        assert_eq!(t.pool(1).responses, 0, "per pool");
        t.response(2, 1); // no such pool
    }

    #[test]
    fn the_first_job_of_a_connection_is_no_block_change() {
        let mut t = Timing::default();
        t.job_height(0, 900_000, 10 * S);
        assert_eq!((t.pool(0).height, t.pool(0).height_us), (900_000, 0));
        t.job_height(0, 900_000, 20 * S); // more jobs on the same block
        assert_eq!(t.pool(0).height_us, 0);
        t.job_height(0, 900_001, 30 * S);
        assert_eq!(t.pool(0).height_us, 30 * S);
        // a lower height (a reorg, a stray job) is no new block
        t.job_height(0, 899_999, 40 * S);
        assert_eq!(t.pool(0).height, 900_001);
        // one pool: no lag
        assert_eq!(t.pool(0).lags, 0);
    }

    #[test]
    fn the_later_pool_lags_the_earlier_one() {
        let mut t = Timing::default();
        t.job_height(0, 100, S);
        t.job_height(1, 100, S);
        t.job_height(0, 101, 10 * S);
        t.job_height(1, 101, 10 * S + 800_000);
        let (a, b) = (t.pool(0), t.pool(1));
        assert_eq!((a.lag_last_us, a.lags), (0, 1));
        assert_eq!((b.lag_last_us, b.lags), (800_000, 1));
        // next block the other way round
        t.job_height(1, 102, 20 * S);
        t.job_height(0, 102, 20 * S + 300_000);
        assert_eq!(t.pool(0).lag_last_us, 300_000);
        assert_eq!(t.pool(0).lag_avg_us, 300_000.0 * WEIGHT);
        assert_eq!(t.pool(1).lag_last_us, 0);
    }

    #[test]
    fn no_lag_after_a_reconnect_or_minutes_apart() {
        let mut t = Timing::default();
        t.job_height(0, 100, S);
        t.job_height(1, 100, S);
        t.job_height(0, 101, 10 * S);
        // pool 1 reconnects and gets 101 as its first job: not a block change
        t.connection(1);
        t.job_height(1, 101, 11 * S);
        assert_eq!(t.pool(1).lags, 0);
        // a block both send, but pool 1 only minutes later: no lag
        t.job_height(0, 102, 20 * S);
        t.job_height(1, 102, 20 * S + MAX_LAG_US + 1);
        assert_eq!((t.pool(0).lags, t.pool(1).lags), (0, 0));
    }

    #[test]
    fn accepted_shares_are_timed_per_pool() {
        let mut t = Timing::default();
        t.accepted(1, 5 * S);
        assert_eq!((t.pool(0).accepted_us, t.pool(1).accepted_us), (0, 5 * S));
    }
}
