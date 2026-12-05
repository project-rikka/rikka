use std::time::{Duration, Instant};

use rikka_app::prelude::*;

use crate::manager::Manager;

const INTERVAL: Duration = Duration::from_millis(100);

pub(crate) fn throttled<P: Send + 'static>(
    sender: Sender<Manager>,
    phase: fn(&P) -> u64,
    deliver: fn(&mut Manager, P),
) -> impl FnMut(P) + Send + 'static {
    let mut last: Option<(Instant, u64)> = None;
    move |progress: P| {
        let now = Instant::now();
        let current = phase(&progress);
        let due = match last {
            Some((at, shown)) => shown != current || now.duration_since(at) >= INTERVAL,
            None => true,
        };
        if !due {
            return;
        }
        last = Some((now, current));
        if sender
            .send(move |manager: &mut Manager| deliver(manager, progress))
            .is_err()
        {
            tracing::debug!("progress after the window closed");
        }
    }
}

pub(crate) fn bar(fraction: Option<f32>) -> Element {
    match fraction {
        Some(fraction) => progress(fraction).fill_width().any(),
        None => progress_indeterminate().fill_width().any(),
    }
}

pub(crate) fn transfer_fraction(done: u64, total: u64) -> Option<f32> {
    (total > 0).then(|| (done as f32 / total as f32).clamp(0.0, 1.0))
}
