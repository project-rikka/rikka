use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use rikka_session::workspaces;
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
use crate::workspaces::{Shown, Workspaces};

const INDICATING: &str = "taskbar.indicators";

const INDICATORS_EVERY: Duration = Duration::from_secs(30);

const VITALS: &str = "taskbar.vitals";

const VOLUME_STEP: f32 = 0.05;

#[derive(Debug, State)]
pub(crate) struct Bar {
    shared: Shared,
    sampling: bool,
    workspaces: Workspaces,
    #[state]
    island: Island,
}

impl Bar {
    #[must_use]
    pub(crate) fn new(shared: Shared, placement: &Placement, shape: Shape) -> Bar {
        let workspaces = Workspaces::new(shared.seam.clone());
        let island = Island::new(
            shared.feeds.clone(),
            shared.recording.clone(),
            placement.name.clone(),
            Dock::new(shape, placement.size),
        );
        Bar {
            shared,
            sampling: false,
            workspaces,
            island,
        }
    }

    pub(crate) fn start(&mut self) {
        let daemons = &self.shared.daemons;
        stream(daemons.sound().changes().map(|_| ()), moved);
        stream(daemons.brightness().changes().map(|_| ()), moved);
        stream(daemons.network().changes().map(|_| ()), moved);
        stream(daemons.battery().main_changes().map(|_| ()), moved);
        stream(self.shared.tray.changes().map(|_| ()), moved);
        stream(self.shared.fold.changes().map(|_| ()), moved);
        stream(self.shared.history.changes(), moved);
        stream(self.shared.quiet.changes().map(|_| ()), moved);
        stream(self.shared.shelf.changes(), Bar::shelved);
        stream(self.shared.percentage.changes(), moved);
        stream(
            self.shared.usage.keyring_changes(),
            |bar: &mut Bar, (): ()| {
                bar.shared.usage.follow_keyring();
                skip_view();
            },
        );
        self.shared.usage.follow_keyring();
        stream(workspaces::states(&self.shared.seam), Bar::spaces_changed);
        self.shared.shelf.tick();
        self.follow_vitals();
        every_keyed(INDICATING, INDICATORS_EVERY, Bar::tick_indicators);
        self.island.start();
    }

    pub(crate) fn moved(&mut self, placement: Placement) {
        let shown = self.shown();
        let resized = self.island.moved(&placement);
        if !resized && shown == self.shown() {
            skip_view();
        }
    }

    fn spaces_changed(&mut self, spaces: workspaces::State) {
        if !self.workspaces.changed(spaces, self.island.output()) {
            skip_view();
        }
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
        self.workspaces.show(self.island.output(), number);
        skip_view();
    }

    pub(crate) fn shown(&self) -> Shown {
        self.workspaces.shown(self.island.output())
    }

    pub(crate) fn open(&mut self) {
        self.shared.open();
    }

    pub(crate) fn nudge_volume(&mut self, detents: f32) {
        let sound = self.shared.daemons.sound();
        if let Some(node) = sound.read(|graph| graph.sink().map(|sink| sink.id)) {
            sound.step(node, detents, VOLUME_STEP);
        }
    }

    pub(crate) fn toggle_mute(&mut self) {
        let sound = self.shared.daemons.sound();
        if let Some(node) = sound.read(|graph| graph.sink().map(|sink| sink.id)) {
            sound.toggle_mute(node);
        }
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
