use std::sync::Arc;

use browser_devtools::{
    BreakpointList, Connection, NetworkParent, ResourceKind, TargetConfiguration, TargetKind,
    ThreadConfiguration,
};
use rikka_app::prelude::*;

use crate::dock::Dock;
use crate::live::{Base, Live};
use crate::relay::Relay;
use crate::toolbox::{EVENTS, Status, Toolbox};

pub(crate) const WATCHED: [ResourceKind; 10] = [
    ResourceKind::ConsoleMessage,
    ResourceKind::ErrorMessage,
    ResourceKind::PlatformMessage,
    ResourceKind::DocumentEvent,
    ResourceKind::NetworkEvent,
    ResourceKind::NetworkEventStacktrace,
    ResourceKind::Source,
    ResourceKind::ThreadState,
    ResourceKind::Stylesheet,
    ResourceKind::CssChange,
];

struct Scoped {
    configuration: Option<TargetConfiguration>,
    thread_configuration: Option<ThreadConfiguration>,
    breakpoints: Option<BreakpointList>,
    network: Option<NetworkParent>,
}

impl Toolbox {
    pub(crate) fn connect(&mut self) {
        let Some(page) = self.page.clone() else {
            return;
        };
        self.status.set(Status::Connecting);
        let key = self.key;
        let runtime = page.runtime().clone();
        spawn(
            async move {
                let browser_id = page
                    .browser_id()
                    .await
                    .map_err(|error| browser_devtools::Error::Engine(error.to_string()))?;
                let connection = browser_devtools::connect_tab(runtime, browser_id).await?;
                let watcher = connection.watcher.clone();
                let (configuration, thread_configuration, breakpoints, network) = (
                    watcher.target_configuration(),
                    watcher.thread_configuration(),
                    watcher.breakpoint_list(),
                    watcher.network_parent(),
                );
                let scoped = Scoped {
                    configuration: configuration.await.ok().map(TargetConfiguration::new),
                    thread_configuration: thread_configuration
                        .await
                        .ok()
                        .map(ThreadConfiguration::new),
                    breakpoints: breakpoints.await.ok().map(BreakpointList::new),
                    network: network.await.ok().map(NetworkParent::new),
                };
                Ok((connection, scoped))
            },
            move |dock: &mut Dock, connected: browser_devtools::Result<(Connection, Scoped)>| {
                if let Some(toolbox) = dock.toolbox_mut(key) {
                    toolbox.connected(connected);
                }
            },
        );
    }

    fn connected(&mut self, connected: browser_devtools::Result<(Connection, Scoped)>) {
        let (connection, scoped) = match connected {
            Ok(connected) => connected,
            Err(error) => {
                tracing::warn!(%error, "failed to open developer tools");
                self.status.set(Status::Failed(error.to_string()));
                return;
            }
        };
        let base = Arc::new(Base {
            client: connection.client,
            root: connection.root,
            globals: connection.globals,
            descriptor: connection.descriptor,
            watcher: connection.watcher,
            configuration: scoped.configuration,
            thread_configuration: scoped.thread_configuration,
            breakpoints: scoped.breakpoints,
            network: scoped.network,
        });
        self.base = Some(Arc::clone(&base));
        self.relay = Some(Relay::start(connection.events));
        self.resubscribe();
        self.apply_configuration();
        let key = self.key;
        let watcher = base.watcher.clone();
        crate::live::run(
            key,
            async move {
                watcher.watch_targets(TargetKind::Frame).await?;
                watcher.watch_targets(TargetKind::Worker).await?;
                watcher.watch_resources(&WATCHED).await
            },
            |toolbox, ()| toolbox.status.set(Status::Ready),
        );
    }

    pub(crate) fn rehome(&mut self) {
        if self.base.is_none() {
            self.connect();
            return;
        }
        self.resubscribe();
        if *self.status == Status::Connecting {
            self.status.set(Status::Ready);
        }
    }

    fn resubscribe(&mut self) {
        let Some(relay) = &self.relay else {
            return;
        };
        let key = self.key;
        stream_keyed(
            (EVENTS, key.0),
            relay.subscribe(),
            move |dock: &mut Dock, event: browser_devtools::ActorEvent| {
                if let Some(toolbox) = dock.toolbox_mut(key) {
                    toolbox.handle(event);
                }
            },
        );
    }

    pub(crate) fn disconnect(&mut self) {
        if let Some(live) = self.live.clone() {
            self.inspector.detach();
            self.accessibility.detach(&live);
        }
        cancel((EVENTS, self.key.0));
        self.live = None;
        self.relay = None;
        self.base = None;
        self.status.set(Status::Closed);
    }

    pub(crate) fn retarget(&mut self, target: browser_devtools::TargetForm) {
        let Some(base) = self.base.clone() else {
            return;
        };
        if self.live.take().is_some() {
            self.inspector.detach();
        }
        let live = Live {
            key: self.key,
            base,
            target,
        };
        self.live = Some(live.clone());
        self.frames.set(Arc::new(Vec::new()));
        self.selected_frame.set(None);
        self.inspector.attach(&live);
        self.console.attach(&live);
        self.debugger.attach(&live);
        self.network.attach(&live, self.preferences().persist_logs);
        self.style_editor.attach(&live);
        self.storage.attach(&live);
        self.accessibility.attach(&live);
        self.application.attach();
        self.memory.attach(&live);
        if let Some(reference) = self.pending_reference.take() {
            self.inspector.inspect_reference(&live, reference);
        }
        if std::mem::take(&mut self.pending_pick) {
            self.toggle_picking();
        }
        self.panel_shown();
    }
}
