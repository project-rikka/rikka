use std::cell::RefCell;
use std::rc::{Rc, Weak};

use rikka_sound::Tap;

#[derive(Clone, Debug, Default)]
pub struct AudioTap(Rc<RefCell<Weak<Tap>>>);

impl AudioTap {
    #[must_use]
    pub fn listen(&self) -> Option<Rc<Tap>> {
        if let Some(shared) = self.0.borrow().upgrade() {
            return Some(shared);
        }
        let tap = Rc::new(
            Tap::listen()
                .inspect_err(|error| tracing::warn!("failed to capture system sound: {error}"))
                .ok()?,
        );
        *self.0.borrow_mut() = Rc::downgrade(&tap);
        Some(tap)
    }
}
