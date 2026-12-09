use std::sync::Arc;

use crate::atomic::AtomicF32;

#[derive(Debug, Clone)]
pub struct Param(Arc<AtomicF32>);

impl Param {
    #[must_use]
    pub fn new(value: f32) -> Self {
        Param(Arc::new(AtomicF32::new(value)))
    }

    #[must_use]
    pub fn get(&self) -> f32 {
        self.0.get()
    }

    pub fn set(&self, value: f32) {
        self.0.set(value);
    }
}
