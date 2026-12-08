use installer_core::{Answers, Disk, Storage};

use crate::{environment::Environment, error::Result, host::Host, probe};

#[derive(Clone, Debug)]
pub struct Machine {
    pub environment: Environment,
    pub disks: Vec<Disk>,
    pub timezones: Vec<String>,
}

impl Machine {
    pub fn probe(host: &dyn Host) -> Result<Machine> {
        Ok(Machine {
            environment: Environment::probe(host),
            disks: probe::disks(host)?,
            timezones: probe::timezones(host)?,
        })
    }

    #[must_use]
    pub fn answers(&self) -> Answers {
        let environment = &self.environment;
        let mut answers = Answers {
            release: environment.release.clone(),
            timezone: environment.timezone.clone(),
            gpus: environment.gpus.clone(),
            lock: environment.lock.clone(),
            storage: Storage::new(self.disks.clone()),
            ..Answers::default()
        };
        if let Ok(catalog) = &environment.catalog {
            answers.offer(catalog.clone());
        }
        answers.nvidia = answers.nvidia_offer().is_some();
        answers.allow_unfree = answers.nvidia;
        answers
    }
}
