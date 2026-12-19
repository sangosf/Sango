//! The async helpers the network and session crates share: starting a
//! task, waiting, deadlines and fixed-period ticks, all on tokio. Kept
//! in one place so those crates never reach for a runtime handle of
//! their own.

/// Start `future` and let it run on its own.
pub fn spawn(future: impl std::future::Future<Output = ()> + Send + 'static) {
    tokio::spawn(future);
}

/// Sleep for `duration`: the runtime's timer, which is why a drive
/// thread runs inside a runtime context.
pub async fn sleep(duration: std::time::Duration) {
    tokio::time::sleep(duration).await;
}

/// A deadline passed before the future finished.
#[derive(Debug, thiserror::Error)]
#[error("deadline elapsed")]
pub struct Elapsed;

/// Run `future` with a deadline.
pub async fn timeout<F: std::future::Future>(duration: std::time::Duration, future: F) -> Result<F::Output, Elapsed> {
    tokio::time::timeout(duration, future).await.map_err(|_| Elapsed)
}

/// A fixed-period tick, for the loops that ping on a cadence.
///
/// Late ticks are dropped rather than queued: a loop that was blocked
/// past several periods wants the next one on schedule, not a burst
/// catching up.
pub struct Ticker {
    inner: tokio::time::Interval,
}

impl Ticker {
    /// Tick every `period`, the first one immediately.
    pub fn immediate(period: std::time::Duration) -> Self {
        let mut inner = tokio::time::interval(period);
        inner.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        Self { inner }
    }

    /// Tick every `period`, starting one period from now.
    pub fn every(period: std::time::Duration) -> Self {
        let mut inner = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        inner.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        Self { inner }
    }

    pub async fn tick(&mut self) {
        self.inner.tick().await;
    }
}
