use std::sync::Arc;

use browser_devtools::{
    ActorEvent, ResourceChange, ResourceKind, TargetForm, TargetKind, resource_changes,
};
use serde_json::Value;

use crate::inspector::PickOutcome;
use crate::toolbox::{Frame, Status, Toolbox};

impl Toolbox {
    pub(crate) fn handle(&mut self, event: ActorEvent) {
        let Some(base) = self.base.clone() else {
            return;
        };
        match event.kind.as_str() {
            "target-available-form" if event.actor == *base.watcher.actor() => {
                if let Some(target) = event.packet.get("target").and_then(TargetForm::from_value) {
                    self.target_available(target);
                }
            }
            "target-destroyed-form" if event.actor == *base.watcher.actor() => {
                if let Some(actor) = event
                    .packet
                    .get("target")
                    .and_then(|target| target.get("actor"))
                    .and_then(Value::as_str)
                {
                    self.target_destroyed(actor);
                }
            }
            "resources-available-array"
            | "resources-updated-array"
            | "resources-destroyed-array" => {
                for change in resource_changes(&event) {
                    self.resources(&change);
                }
            }
            "descriptor-destroyed" if event.actor == *base.descriptor.actor() => {
                self.status.set(Status::Closed);
                self.close();
            }
            _ => self.panel_event(&event),
        }
    }

    fn target_available(&mut self, target: TargetForm) {
        if target.kind == TargetKind::Frame && target.is_top_level {
            self.retarget(target);
            return;
        }
        let mut frames = Vec::clone(&self.frames);
        frames.retain(|frame| frame.target.actor != target.actor);
        frames.push(Frame {
            target: target.clone(),
        });
        self.frames.set(Arc::new(frames));
        if let Some(live) = self.live.clone() {
            match target.kind {
                TargetKind::Frame => self.inspector.frame_available(&target),
                _ => self.debugger.worker_available(&live, &target),
            }
        }
    }

    fn target_destroyed(&mut self, actor: &str) {
        let mut frames = Vec::clone(&self.frames);
        let before = frames.len();
        frames.retain(|frame| frame.target.actor.as_str() != actor);
        if frames.len() != before {
            self.frames.set(Arc::new(frames));
        }
        self.debugger.worker_destroyed(actor);
        self.inspector.frame_destroyed(actor);
        if self.selected_frame.as_deref() == Some(actor) {
            self.selected_frame.set(None);
        }
    }

    fn resources(&mut self, change: &ResourceChange) {
        let Some(live) = self.live.clone() else {
            return;
        };
        let kind = match change {
            ResourceChange::Available(kind, _)
            | ResourceChange::Updated(kind, _)
            | ResourceChange::Destroyed(kind, _) => *kind,
        };
        let persist = self.preferences().persist_logs;
        match kind {
            ResourceKind::ConsoleMessage
            | ResourceKind::ErrorMessage
            | ResourceKind::PlatformMessage
            | ResourceKind::CssMessage => self.console.resources(change, persist),
            ResourceKind::DocumentEvent => {
                self.document_event(change);
                self.console.resources(change, persist);
                self.network.resources(change, persist);
            }
            ResourceKind::NetworkEvent | ResourceKind::NetworkEventStacktrace => {
                self.network.resources(change, persist);
                self.console.resources(change, persist);
            }
            ResourceKind::Source | ResourceKind::ThreadState => {
                self.debugger.resources(&live, change);
            }
            ResourceKind::Stylesheet => {
                self.style_editor.resources(&live, change);
                self.inspector.style_sheets(change);
            }
            ResourceKind::CssChange => self.inspector.css_changes(change),
            ResourceKind::Cookies
            | ResourceKind::LocalStorage
            | ResourceKind::SessionStorage
            | ResourceKind::IndexedDb
            | ResourceKind::CacheStorage
            | ResourceKind::ExtensionStorage => self.storage.resources(&live, change),
            ResourceKind::Websocket
            | ResourceKind::ServerSentEvent
            | ResourceKind::NetworkEventDecodedBodySize
            | ResourceKind::CssRegisteredProperties
            | ResourceKind::Reflow
            | ResourceKind::SessionHistory
            | ResourceKind::LastPrivateContextExit => {}
        }
    }

    fn document_event(&mut self, change: &ResourceChange) {
        let ResourceChange::Available(_, events) = change else {
            return;
        };
        for event in events {
            let top_level = event
                .get("isFrameSwitching")
                .and_then(Value::as_bool)
                .is_none_or(|switching| !switching);
            if event.get("name").and_then(Value::as_str) == Some("will-navigate") && top_level {
                self.picking.set(false);
                self.inspector.will_navigate();
            }
        }
    }

    pub(crate) fn deliver_watched(&mut self) {
        for (watch, result) in self.console.take_watched() {
            self.debugger.watched(watch, result);
        }
    }

    fn panel_event(&mut self, event: &ActorEvent) {
        let Some(live) = self.live.clone() else {
            return;
        };
        if let Some(outcome) = self.inspector.event(&live, event) {
            match outcome {
                PickOutcome::Picked | PickOutcome::Canceled => self.picking_finished(),
                PickOutcome::Handled => {}
            }
            return;
        }
        if self.console.event(event) {
            self.deliver_watched();
            return;
        }
        if self.debugger.event(&live, event)
            || self.storage.event(&live, event)
            || self.accessibility.event(&live, event)
            || self.performance.event(&live, event)
        {
            return;
        }
        if event.kind == "colorPicked"
            && let Some(color) = event.packet.get("color").and_then(Value::as_str)
        {
            rikka_ui::clipboard::set_text(color);
        }
    }
}
