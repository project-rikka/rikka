const NICE: i32 = -10;

pub(crate) fn raise(thread: &str) {
    match rikka_rtkit::make_thread_high_priority(NICE) {
        Ok(grant) => tracing::debug!(thread, nice = grant.level, "raised a thread"),
        Err(error) => tracing::info!(thread, "runs at normal priority: {error}"),
    }
}
