use std::time::{Duration, Instant};

const APART: Duration = Duration::from_secs(30);

const ROUNDS_AFTER_DRAWING: u8 = 2;

#[derive(Debug, Default)]
pub(crate) struct Housekeeping(Option<Round>);

#[derive(Clone, Copy, Debug)]
struct Round {
    due: Instant,
    left: u8,
}

impl Housekeeping {
    pub(crate) fn drew(&mut self) {
        let due = self.due().unwrap_or_else(|| Instant::now() + APART);
        self.0 = Some(Round {
            due,
            left: ROUNDS_AFTER_DRAWING,
        });
    }

    pub(crate) fn due(&self) -> Option<Instant> {
        self.0.map(|round| round.due)
    }

    pub(crate) fn run(&mut self, now: Instant) {
        let Some(round) = self.0.filter(|round| round.due <= now) else {
            return;
        };
        rikka_text::sweep();
        self.0 = match round.left - 1 {
            0 => {
                rikka_heap::return_free_memory();
                None
            }
            left => {
                rikka_heap::return_free_rust_memory();
                Some(Round {
                    due: now + APART,
                    left,
                })
            }
        };
    }
}
