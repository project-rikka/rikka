use rikka_sync::Mutex;

/// Idle resources of one kind, such as read-only database connections, kept for reuse.
///
/// A caller takes an idle resource or opens a new one, works with it and gives it back; at most
/// the configured number of resources stay idle and the rest are dropped.
#[derive(Debug)]
pub struct IdlePool<T> {
    idle: Mutex<Vec<T>>,
    most_idle: usize,
}

impl<T> IdlePool<T> {
    /// A pool that keeps at most `most_idle` resources between uses.
    #[must_use]
    pub fn new(most_idle: usize) -> Self {
        Self {
            idle: Mutex::new(Vec::new()),
            most_idle,
        }
    }

    /// Runs `work` on an idle resource, or on one made by `open` when none is idle, and keeps
    /// the resource idle afterwards if there is room.
    pub fn with<R, E>(
        &self,
        open: impl FnOnce() -> Result<T, E>,
        work: impl FnOnce(&mut T) -> R,
    ) -> Result<R, E> {
        let reused = self.idle.lock().pop();
        let mut resource = match reused {
            Some(resource) => resource,
            None => open()?,
        };
        let outcome = work(&mut resource);
        let mut idle = self.idle.lock();
        if idle.len() < self.most_idle {
            idle.push(resource);
        }
        Ok(outcome)
    }

    /// Drops every idle resource.
    pub fn clear(&self) {
        self.idle.lock().clear();
    }
}
