use std::time::Duration;

use rikka_agent::Notice;
use rikka_app::prelude::*;

use crate::project::runner::Runner;
use crate::setup::Setup;

use super::Project;

const AFTERMATH: Duration = Duration::from_secs(120);
const SETTLING: &str = "ade-slept";

impl Project {
    pub(crate) fn sleeping(&mut self) {
        self.asleep = true;
        let running = self
            .runners
            .iter()
            .filter(|(_, runner)| runner.is_running())
            .map(|(thread, _)| thread.to_owned());
        self.slept.extend(running);
        skip_view();
    }

    pub(crate) fn waking(&mut self, setup: &Setup) {
        self.asleep = false;
        for thread in std::mem::take(&mut self.cut_short) {
            self.resume(&thread);
            self.woke(&thread, setup);
        }
        after_keyed(SETTLING, AFTERMATH, |project: &mut Project| {
            if !project.asleep {
                project.slept.clear();
            }
            skip_view();
        });
    }

    pub(super) fn stopped_by_sleep(&mut self, thread: &str, failed: bool) -> bool {
        if !self.slept.remove(thread) || !failed {
            return false;
        }
        match self.asleep {
            true => {
                self.cut_short.insert(thread.to_owned());
            }
            false => self.resume(thread),
        }
        true
    }

    fn resume(&mut self, thread: &str) {
        let Some(assistant) = self.runners.get(thread).and_then(Runner::assistant) else {
            return;
        };
        assistant.notices().post(Notice::new(ade_prompt::SLEPT));
    }
}
