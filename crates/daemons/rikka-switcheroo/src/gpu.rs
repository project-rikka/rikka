#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gpu {
    pub name: String,
    pub environment: Vec<(String, String)>,
    pub is_default: bool,
    pub is_discrete: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GpuPreference {
    #[default]
    Default,
    NonDefault,
}

impl GpuPreference {
    #[must_use]
    pub fn of(prefers_non_default: bool) -> GpuPreference {
        match prefers_non_default {
            true => GpuPreference::NonDefault,
            false => GpuPreference::Default,
        }
    }

    #[must_use]
    pub fn other(self) -> GpuPreference {
        match self {
            GpuPreference::Default => GpuPreference::NonDefault,
            GpuPreference::NonDefault => GpuPreference::Default,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub has_dual_gpu: bool,
    pub gpus: Vec<Gpu>,
}

impl State {
    #[must_use]
    pub fn read() -> State {
        crate::session::read_once()
    }

    #[must_use]
    pub fn default_gpu(&self) -> Option<&Gpu> {
        self.gpus.iter().find(|gpu| gpu.is_default)
    }

    #[must_use]
    pub fn non_default(&self) -> Option<&Gpu> {
        let mut offloadable = self
            .gpus
            .iter()
            .filter(|gpu| !gpu.is_default && !gpu.environment.is_empty());
        let first = offloadable.clone().next();
        offloadable.find(|gpu| gpu.is_discrete).or(first)
    }

    #[must_use]
    pub fn gpu(&self, preference: GpuPreference) -> Option<&Gpu> {
        match preference {
            GpuPreference::Default => self.default_gpu(),
            GpuPreference::NonDefault => self.non_default(),
        }
    }

    #[must_use]
    pub fn offers_choice(&self) -> bool {
        self.has_dual_gpu && self.non_default().is_some()
    }

    #[must_use]
    pub fn environment(&self, preference: GpuPreference) -> &[(String, String)] {
        match preference {
            GpuPreference::Default => &[],
            GpuPreference::NonDefault => self
                .non_default()
                .map_or(&[], |gpu| gpu.environment.as_slice()),
        }
    }
}
