#[must_use = "CAP_SYS_NICE is dropped from the state thread after output setup"]
#[derive(Debug)]
pub(crate) struct NiceCapability {
    has_sys_nice: bool,
}

impl NiceCapability {
    pub(crate) fn without_inheritance() -> Self {
        let has_sys_nice = rikka_rtkit::keep_sys_nice_to_this_process().unwrap_or_else(|error| {
            tracing::warn!("cannot keep capabilities to this process: {error}");
            false
        });
        Self { has_sys_nice }
    }

    pub(crate) fn foretell(&self) {
        match self.has_sys_nice {
            true => tracing::info!(
                "CAP_SYS_NICE held; high-priority GPU queues and frame loop enabled, children do not inherit it"
            ),
            false => tracing::info!(
                "CAP_SYS_NICE not held; GPU queues run at normal priority (grant with `sudo setcap cap_sys_nice+ep {}`)",
                std::env::current_exe().map_or_else(
                    |_| "the compositor's binary".to_owned(),
                    |path| path.display().to_string()
                )
            ),
        }
    }

    pub(crate) fn leave_state_thread(self) {
        if !self.has_sys_nice {
            return;
        }
        match rikka_rtkit::drop_sys_nice() {
            Ok(_) => tracing::debug!("dropped CAP_SYS_NICE on state thread"),
            Err(error) => {
                tracing::warn!("cannot drop CAP_SYS_NICE on state thread: {error}")
            }
        }
    }
}
