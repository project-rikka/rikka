use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use rikka_session::workspaces::COUNT;
use rikka_sysmon::Vitals;
use rikka_types::Rect;
use rikka_ui::{State, cancel, every_keyed, skip_view, stream, stream_keyed};
use shell_kit::Placement;
use shell_kit::taskbar::Shape;

use crate::dock::Dock;
use crate::dropdown_panel::Opening;
use crate::indicators::Kind;
use crate::island::Island;
use crate::shared::Shared;
use crate::status::Bell;
use crate::tasks::Tasks;

const INDICATING: &str = "taskbar.indicators";

const INDICATORS_EVERY: Duration = Duration::from_secs(30);

const VITALS: &str = "taskbar.vitals";

const VOLUME_STEP: f32 = 0.05;

#[derive(Debug, State)]
pub(crate) struct Bar {
    shared: Shared,
    sampling: bool,
    #[state]
    island: Island,
}

impl Bar {
    #[must_use]
    pub(crate) fn new(shared: Shared, placement: &Placement, shape: Shape) -> Bar {
        let tasks = Tasks::new(
            shared.seam.clone(),
            shared.apps.clone(),
            placement.name.clone(),
        );
        let island = Island::new(
            shared.feeds.clone(),
            shared.recording.clone(),
            tasks,
            shared.menu.clone(),
            Dock::new(shape, placement.size),
        );
        Bar {
            shared,
            sampling: false,
            island,
        }
    }

    pub(crate) fn start(&mut self) {
        let daemons = &self.shared.daemons;
        stream(daemons.sound().changes().map(|_| ()), moved);
        stream(daemons.network().changes().map(|_| ()), moved);
        stream(daemons.battery().main_changes().map(|_| ()), moved);
        stream(self.shared.tray.changes().map(|_| ()), moved);
        stream(self.shared.fold.changes().map(|_| ()), moved);
        stream(self.shared.apps.installed().changes(), moved);
        stream(self.shared.apps.icons().indexed(), moved);
        stream(self.shared.history.changes(), moved);
        stream(self.shared.quiet.changes().map(|_| ()), moved);
        stream(self.shared.shelf.changes(), Bar::shelved);
        stream(self.shared.percentage.changes(), moved);
        self.shared.shelf.tick();
        self.follow_vitals();
        every_keyed(INDICATING, INDICATORS_EVERY, Bar::tick_indicators);
        self.island.start();
    }

    pub(crate) fn moved(&mut self, placement: Placement) {
        self.island.moved(&placement);
    }

    pub(crate) fn shared(&self) -> &Shared {
        &self.shared
    }

    pub(crate) fn island(&self) -> &Island {
        &self.island
    }

    pub(crate) fn dock(&self) -> Dock {
        self.island.dock()
    }

    pub(crate) fn bell(&self) -> Option<Bell> {
        Bell::new(self.shared.quiet.get(), self.shared.history.is_unread())
    }

    pub(super) fn stop_recording(&mut self) {
        self.shared.stop_recording();
    }

    pub(crate) fn show(&mut self, number: usize) {
        self.island.tasks().show(number);
        skip_view();
    }

    pub(crate) fn showing(&self) -> usize {
        self.island.tasks().board().showing
    }

    pub(crate) fn holding(&self) -> [bool; COUNT] {
        self.island.tasks().holding()
    }

    pub(crate) fn open(&mut self) {
        self.shared.open();
    }

    pub(crate) fn nudge_volume(&mut self, detents: f32) {
        let sound = self.shared.daemons.sound();
        let Some((node, volume)) = sound
            .state()
            .sink()
            .map(|sink| (sink.id, sink.volume.clone()))
        else {
            return;
        };
        let level = volume.level();
        let steps = (level / VOLUME_STEP).round() + detents;
        sound.set_level(node, (steps * VOLUME_STEP).clamp(0.0, level.max(1.0)));
        if detents > 0.0 && volume.muted() {
            sound.mute(node, false);
        }
    }

    pub(crate) fn toggle_mute(&mut self) {
        let sound = self.shared.daemons.sound();
        let Some((node, muted)) = sound
            .state()
            .sink()
            .map(|sink| (sink.id, sink.volume.muted()))
        else {
            return;
        };
        sound.mute(node, !muted);
    }

    pub(crate) fn unfold(&mut self, chevron: Rect) {
        let opening = self.opening(chevron);
        self.shared.fold.unfold(opening);
    }

    pub(super) fn indicate(&mut self, kind: Kind, at: Rect) {
        let opening = self.opening(at);
        self.shared.shelf.open(kind, opening);
    }

    fn opening(&self, at: Rect) -> Opening {
        let dock = self.dock();
        Opening {
            from: dock.on_output(at),
            edge: dock.edge(),
        }
    }

    fn tick_indicators(&mut self) {
        self.shared.shelf.tick();
        skip_view();
    }

    fn shelved(&mut self, (): ()) {
        self.follow_vitals();
    }

    fn follow_vitals(&mut self) {
        let wanted = self.shared.shelf.samples_vitals();
        if wanted == self.sampling {
            return;
        }
        self.sampling = wanted;
        if !wanted {
            return cancel(VITALS);
        }
        let machine = self.shared.feeds.services.machine();
        self.shared.shelf.monitor().record(machine.state());
        stream_keyed(
            VITALS,
            machine.changes(),
            |bar: &mut Bar, vitals: Arc<Vitals>| {
                bar.shared.shelf.monitor().record(vitals);
                skip_view();
            },
        );
    }
}

fn moved(_: &mut Bar, (): ()) {}
