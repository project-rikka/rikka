use rikka_nt_abi::layout::peb;
use rikka_nt_kernel::subsystem::{User, process_environment};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) band: u32,
    pub(crate) is_shell_managed: bool,
}

impl Standing {
    const DESKTOP_BAND: u32 = 1;
    const APP_BAND: u32 = 15;

    pub(crate) const ORDINARY: Self = Self {
        band: Self::DESKTOP_BAND,
        is_shell_managed: false,
    };
    const APP: Self = Self {
        band: Self::APP_BAND,
        is_shell_managed: true,
    };

    pub(crate) fn of_caller() -> Self {
        let traits = User::<u8>::new(process_environment() + peb::BIT_FIELD as u64).read();
        let is_contained = traits.is_ok_and(|traits| traits & peb::CONTAINED != 0);
        if is_contained {
            Self::APP
        } else {
            Self::ORDINARY
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WantedStanding {
    pub(crate) band: Option<u32>,
    pub(crate) is_shell_managed: bool,
}

impl WantedStanding {
    pub(crate) fn beside(self, relative: Option<Standing>) -> Standing {
        let usual = relative.unwrap_or_else(Standing::of_caller);
        Standing {
            band: self.band.unwrap_or(usual.band),
            is_shell_managed: self.is_shell_managed || usual.is_shell_managed,
        }
    }
}
