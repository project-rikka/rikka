use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::time::Instant;

pub(crate) const BULK_SHARE: f64 = 0.4;
const LOWEST_BULK_BPS: u64 = 200_000;
const CHUNK: usize = 16 * 1024;
const BURST: Duration = Duration::from_millis(20);

#[derive(Debug, Default)]
pub(crate) struct BulkLane {
    rate_bps: AtomicU64,
    transfers: AtomicUsize,
}

struct Transfer<'a>(&'a BulkLane);

impl Drop for Transfer<'_> {
    fn drop(&mut self) {
        self.0.transfers.fetch_sub(1, Ordering::Relaxed);
    }
}

impl BulkLane {
    pub(crate) fn is_busy(&self) -> bool {
        self.transfers.load(Ordering::Relaxed) > 0
    }

    pub(crate) fn set_rate(&self, rate_bps: u64) {
        self.rate_bps.store(rate_bps, Ordering::Relaxed);
    }

    pub(crate) async fn send(
        &self,
        stream: &mut quinn::SendStream,
        bytes: &[u8],
    ) -> Result<(), quinn::WriteError> {
        self.transfers.fetch_add(1, Ordering::Relaxed);
        let _transfer = Transfer(self);
        let mut due = Instant::now();
        for chunk in bytes.chunks(CHUNK) {
            stream.write_all(chunk).await?;
            let now = Instant::now();
            due = due.max(now.checked_sub(BURST).unwrap_or(now)) + self.duration_of(chunk.len());
            if due > now {
                tokio::time::sleep_until(due).await;
            }
        }
        Ok(())
    }

    fn duration_of(&self, bytes: usize) -> Duration {
        let transfers = self.transfers.load(Ordering::Relaxed).max(1) as u64;
        let rate = (self.rate_bps.load(Ordering::Relaxed) / transfers).max(LOWEST_BULK_BPS);
        Duration::from_secs_f64(bytes as f64 * 8.0 / rate as f64)
    }
}
