use rikka_seam::Request;
use rikka_session::shortcuts::Shortcut;
use shell_kit::{EXIT_DURATION, Feature, OPEN, PresenceService, Shell, SurfaceDesc};

use crate::replay::chooser::{CAPABILITY, Chooser, SUBJECT, SUMMARY, Shared};
use crate::replay::{saving, view};

#[derive(Debug, Default)]
pub struct InstantReplay;

impl InstantReplay {
    #[must_use]
    pub fn new() -> InstantReplay {
        InstantReplay
    }
}

impl Feature for InstantReplay {
    fn install(self, shell: Shell) -> Shell {
        let service = PresenceService::new(CAPABILITY, SUMMARY, SUBJECT);
        let presence = service.presence();
        let shell = shell.service(service);
        let shared = Shared::new(shell.seam());
        shell
            .on_shortcuts(|shortcut| {
                (shortcut == Shortcut::ChooseReplay).then(|| Request::new(CAPABILITY, OPEN))
            })
            .on_activations(|host, activation| {
                if activation.shortcut == Shortcut::SaveReplay {
                    saving::save_now(host.seam().clone());
                }
            })
            .surface(
                SurfaceDesc::new(move || Chooser::new(shared.clone()), view::view)
                    .on_start(Chooser::start)
                    .name("replay")
                    .modal(presence, EXIT_DURATION),
            )
    }
}
