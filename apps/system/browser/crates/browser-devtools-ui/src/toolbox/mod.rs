mod connect;
mod events;
mod view;

use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use browser_devtools::{
    ColorSchemeSimulation, Configuration, HighlighterKind, ResourceKind, ScreenshotRequest,
    TargetForm,
};
use rikka_app::prelude::*;
use rikka_web::{NodeReference, Session};

use crate::accessibility::AccessibilityPanel;
use crate::application::ApplicationPanel;
use crate::console::{ConsolePanel, Filters};
use crate::debugger::DebuggerPanel;
use crate::dock::{Host, Placement, ToolboxKey};
use crate::inspector::InspectorPanel;
use crate::live::{Base, Live};
use crate::memory::MemoryPanel;
use crate::network::NetworkPanel;
use crate::panel::Panel;
use crate::performance::PerformancePanel;
use crate::preferences::Preferences;
use crate::relay::Relay;
use crate::responsive::ResponsiveMode;
use crate::storage::StoragePanel;
use crate::style_editor::StyleEditorPanel;

pub(crate) use view::view;

const EVENTS: &str = "rikka-browser-devtools-events";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Status {
    #[default]
    Connecting,
    Ready,
    Failed(String),
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Frame {
    pub(crate) target: TargetForm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Overlays {
    pub(crate) rulers: bool,
    pub(crate) measuring: bool,
    pub(crate) paint_flashing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Emulation {
    pub(crate) javascript_disabled: bool,
    pub(crate) color_scheme: ColorSchemeSimulation,
    pub(crate) print: bool,
    pub(crate) reduced_motion: bool,
    pub(crate) offline: bool,
    pub(crate) service_workers_over_http: bool,
}

#[derive(State)]
pub struct Toolbox {
    #[untracked]
    key: ToolboxKey,
    #[untracked]
    page: Option<Session>,
    #[untracked]
    host: Rc<dyn Host>,
    #[untracked]
    base: Option<Arc<Base>>,
    #[untracked]
    relay: Option<Relay>,
    #[untracked]
    live: Option<Live>,
    #[untracked]
    pending_reference: Option<NodeReference>,
    #[untracked]
    pending_pick: bool,
    status: Tracked<Status>,
    panel: Tracked<Panel>,
    previous: Tracked<Panel>,
    split_console: Tracked<bool>,
    split_ratio: Tracked<f32>,
    picking: Tracked<bool>,
    notice: Tracked<Option<String>>,
    frames: Tracked<Arc<Vec<Frame>>>,
    selected_frame: Tracked<Option<String>>,
    overlays: Tracked<Overlays>,
    emulation: Tracked<Emulation>,
    placement: Tracked<Placement>,
    #[state]
    pub(crate) inspector: InspectorPanel,
    #[state]
    pub(crate) console: ConsolePanel,
    #[state]
    pub(crate) debugger: DebuggerPanel,
    #[state]
    pub(crate) network: NetworkPanel,
    #[state]
    pub(crate) style_editor: StyleEditorPanel,
    #[state]
    pub(crate) performance: PerformancePanel,
    #[state]
    pub(crate) memory: MemoryPanel,
    #[state]
    pub(crate) storage: StoragePanel,
    #[state]
    pub(crate) accessibility: AccessibilityPanel,
    #[state]
    pub(crate) application: ApplicationPanel,
    #[state]
    pub(crate) responsive: ResponsiveMode,
}

impl fmt::Debug for Toolbox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Toolbox")
            .field("key", &self.key)
            .field("status", &*self.status)
            .field("panel", &*self.panel)
            .finish_non_exhaustive()
    }
}

impl Toolbox {
    pub(crate) fn new(key: ToolboxKey, page: Session, host: Rc<dyn Host>) -> Toolbox {
        let mut toolbox = Toolbox::spare(host);
        toolbox.key = key;
        toolbox.page = Some(page);
        toolbox
    }

    pub(crate) fn spare(host: Rc<dyn Host>) -> Toolbox {
        let preferences = host.preferences();
        Toolbox {
            key: ToolboxKey(u64::MAX),
            page: None,
            host,
            base: None,
            relay: None,
            live: None,
            pending_reference: None,
            pending_pick: false,
            status: Tracked::new(Status::Connecting),
            panel: Tracked::new(preferences.panel),
            previous: Tracked::new(Panel::Console),
            split_console: Tracked::new(preferences.split_console),
            split_ratio: Tracked::new(0.65),
            picking: Tracked::new(false),
            notice: Tracked::new(None),
            frames: Tracked::new(Arc::new(Vec::new())),
            selected_frame: Tracked::new(None),
            overlays: Tracked::new(Overlays::default()),
            emulation: Tracked::new(Emulation::default()),
            placement: Tracked::new(preferences.placement),
            inspector: InspectorPanel::new(),
            console: ConsolePanel::new(),
            debugger: DebuggerPanel::new(),
            network: NetworkPanel::new(),
            style_editor: StyleEditorPanel::new(),
            performance: PerformancePanel::new(),
            memory: MemoryPanel::new(),
            storage: StoragePanel::new(),
            accessibility: AccessibilityPanel::new(),
            application: ApplicationPanel::new(),
            responsive: ResponsiveMode::new(),
        }
    }

    #[must_use]
    pub fn key(&self) -> ToolboxKey {
        self.key
    }

    #[must_use]
    pub fn page(&self) -> Option<&Session> {
        self.page.as_ref()
    }

    pub(crate) fn placement(&self) -> Placement {
        *self.placement
    }

    pub(crate) fn size(&self) -> f32 {
        self.host.preferences().size
    }

    pub(crate) fn panel(&self) -> Panel {
        *self.panel
    }

    pub(crate) fn responsive(&self) -> &ResponsiveMode {
        &self.responsive
    }

    pub(crate) fn host(&self) -> &Rc<dyn Host> {
        &self.host
    }

    pub(crate) fn live(&self) -> Option<&Live> {
        self.live.as_ref()
    }

    pub(crate) fn status(&self) -> &Status {
        &self.status
    }

    pub(crate) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(crate) fn frames(&self) -> &Arc<Vec<Frame>> {
        &self.frames
    }

    pub(crate) fn selected_frame(&self) -> Option<&str> {
        self.selected_frame.as_deref()
    }

    pub(crate) fn overlays(&self) -> Overlays {
        *self.overlays
    }

    pub(crate) fn emulation(&self) -> &Emulation {
        &self.emulation
    }

    pub(crate) fn preferences(&self) -> Preferences {
        Preferences {
            placement: *self.placement,
            ..self.host.preferences()
        }
    }

    pub(crate) fn is_picking(&self) -> bool {
        *self.picking
    }

    pub(crate) fn split_console(&self) -> bool {
        *self.split_console && *self.panel != Panel::Console
    }

    pub(crate) fn split_ratio(&self) -> f32 {
        *self.split_ratio
    }

    pub(crate) fn select(&mut self, panel: Panel) {
        if *self.panel == panel {
            return;
        }
        let previous = *self.panel;
        self.previous.set(previous);
        self.panel.set(panel);
        if panel != Panel::Settings {
            self.update_preferences(|preferences| preferences.panel = panel);
        }
        self.panel_shown();
    }

    pub(crate) fn select_previous(&mut self) {
        let previous = *self.previous;
        self.select(previous);
    }

    pub(crate) fn cycle(&mut self, forward: bool) {
        let tools = Panel::TOOLS;
        let at = tools
            .iter()
            .position(|panel| *panel == *self.panel)
            .unwrap_or(0);
        let next = match forward {
            true => (at + 1) % tools.len(),
            false => (at + tools.len() - 1) % tools.len(),
        };
        self.select(tools[next]);
    }

    fn panel_shown(&mut self) {
        let Some(live) = self.live.clone() else {
            return;
        };
        match *self.panel {
            Panel::Storage => self.storage.shown(&live),
            Panel::Accessibility => self.accessibility.shown(&live),
            Panel::Application => self.application.shown(&live),
            Panel::Memory => self.memory.shown(&live),
            Panel::Performance => self.performance.shown(&live),
            Panel::StyleEditor => self.style_editor.shown(&live),
            _ => {}
        }
    }

    pub(crate) fn toggle_split_console(&mut self) {
        if *self.panel == Panel::Console {
            self.select_previous();
            return;
        }
        let split = !*self.split_console;
        self.split_console.set(split);
        self.update_preferences(|preferences| preferences.split_console = split);
        if split {
            self.console.focus_input();
        }
    }

    pub(crate) fn resize_split(&mut self, ratio: f32) {
        self.split_ratio.set(ratio.clamp(0.2, 0.9));
    }

    pub(crate) fn set_size(&mut self, size: f32) {
        self.update_preferences(|preferences| preferences.size = size.clamp(0.1, 0.9));
    }

    pub(crate) fn place(&mut self, placement: Placement) {
        let was = self.placement();
        if was == placement {
            return;
        }
        self.placement.set(placement);
        self.update_preferences(|preferences| preferences.placement = placement);
        if was.is_docked() != placement.is_docked() {
            self.host.place(self.key, placement);
        }
    }

    pub(crate) fn update_preferences(&self, change: impl FnOnce(&mut Preferences)) {
        let current = self.host.preferences();
        let mut preferences = current;
        change(&mut preferences);
        if preferences != current {
            self.host.set_preferences(preferences);
        }
    }

    pub(crate) fn set_persist_logs(&mut self, persist: bool) {
        self.update_preferences(|preferences| preferences.persist_logs = persist);
        if let Some(live) = &self.live {
            self.network.send_persist(live, persist);
        }
    }

    pub(crate) fn set_timestamps(&self, shown: bool) {
        self.update_preferences(|preferences| preferences.timestamps = shown);
    }

    pub(crate) fn set_console_filters(&mut self, change: impl FnOnce(&mut Filters)) {
        let was = self.console.filters().css;
        self.console.set_filters(change);
        let css = self.console.filters().css;
        if css != was {
            self.watch_css_messages(css);
        }
    }

    fn watch_css_messages(&self, watched: bool) {
        let Some(base) = &self.base else {
            return;
        };
        match watched {
            true => crate::live::run(
                self.key,
                base.watcher.watch_resources(&[ResourceKind::CssMessage]),
                |_, ()| {},
            ),
            false => base.watcher.unwatch_resources(&[ResourceKind::CssMessage]),
        }
    }

    pub(crate) fn close(&mut self) {
        self.host.close(self.key);
    }

    pub(crate) fn report(&mut self, error: browser_devtools::Error) {
        tracing::warn!(%error, "devtools request failed");
        if error.is_missing_actor() {
            return;
        }
        self.notice.set(Some(error.to_string()));
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice.set(None);
    }

    pub(crate) fn inspect_reference(&mut self, reference: NodeReference) {
        match self.live.clone() {
            Some(live) => self.inspector.inspect_reference(&live, reference),
            None => self.pending_reference = Some(reference),
        }
    }

    pub(crate) fn start_picking(&mut self) {
        let Some(live) = self.live.clone() else {
            self.pending_pick = true;
            return;
        };
        if *self.picking {
            self.inspector.cancel_pick(&live);
            self.picking.set(false);
            return;
        }
        self.select(Panel::Inspector);
        self.picking.set(true);
        self.inspector.pick(&live);
    }

    pub(crate) fn picking_finished(&mut self) {
        self.picking.set(false);
    }

    pub(crate) fn select_frame(&mut self, actor: Option<String>) {
        self.selected_frame.set(actor);
    }

    pub(crate) fn toggle_overlay(&mut self, change: impl FnOnce(&mut Overlays)) {
        let Some(live) = self.live.clone() else {
            return;
        };
        let was = *self.overlays;
        let mut overlays = was;
        change(&mut overlays);
        self.overlays.set(overlays);
        if overlays.rulers != was.rulers {
            self.inspector
                .toggle_page_highlighter(&live, HighlighterKind::Rulers, overlays.rulers);
        }
        if overlays.measuring != was.measuring {
            self.inspector.toggle_page_highlighter(
                &live,
                HighlighterKind::MeasuringTool,
                overlays.measuring,
            );
        }
    }

    pub(crate) fn emulate(&mut self, change: impl FnOnce(&mut Emulation)) {
        let mut emulation = (*self.emulation).clone();
        change(&mut emulation);
        if emulation == *self.emulation {
            return;
        }
        self.emulation.set(emulation);
        self.apply_configuration();
    }

    pub(crate) fn set_cache_disabled(&mut self, disabled: bool) {
        self.update_preferences(|preferences| preferences.disable_cache = disabled);
        self.apply_configuration();
    }

    pub(crate) fn apply_configuration(&mut self) {
        let Some(configuration) = self
            .base
            .as_ref()
            .and_then(|base| base.configuration.clone())
        else {
            return;
        };
        let emulation = &*self.emulation;
        let responsive = self.responsive.configuration();
        let update = Configuration {
            cache_disabled: Some(self.preferences().disable_cache),
            javascript_enabled: Some(!emulation.javascript_disabled),
            color_scheme: Some(emulation.color_scheme),
            print_simulation: Some(emulation.print),
            reduced_motion: Some(emulation.reduced_motion),
            offline: Some(emulation.offline),
            service_workers_testing: Some(emulation.service_workers_over_http),
            ..responsive
        };
        crate::live::run(self.key, configuration.update(&update), |_, ()| {});
    }

    pub(crate) fn screenshot(&mut self, full_page: bool) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.take_screenshot(
            &live,
            ScreenshotRequest {
                full_page,
                ..ScreenshotRequest::default()
            },
        );
    }

    pub(crate) fn take_screenshot(&mut self, live: &Live, request: ScreenshotRequest) {
        let (Some(content), Some(parent), Some(context)) = (
            live.screenshot_content(),
            live.base.globals.screenshot_actor.clone(),
            live.target.browsing_context_id,
        ) else {
            return;
        };
        let capture = browser_devtools::capture_screenshot(
            live.client(),
            &content,
            &parent,
            context,
            &request,
        );
        live.run(capture, |toolbox, shot| match (shot.data, shot.error) {
            (Some(data), _) => crate::save::save_data_url(&data, shot.filename.as_deref()),
            (None, Some(error)) => toolbox.notice.set(Some(error.to_string())),
            (None, None) => {}
        });
    }

    pub(crate) fn reload(&mut self, bypass_cache: bool) {
        if let Some(base) = &self.base {
            crate::live::run(self.key, base.descriptor.reload(bypass_cache), |_, ()| {});
        }
    }

    pub(crate) fn open_url(&self, url: &str) {
        self.host.open_url(self.key, url);
    }

    pub(crate) fn reveal_source(&mut self, url: &str, line: u32, column: u32) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.select(Panel::Debugger);
        self.debugger.reveal_url(&live, url, line, column);
    }

    pub(crate) fn reveal_source_actor(
        &mut self,
        actor: &browser_devtools::ActorId,
        line: u32,
        column: u32,
    ) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.select(Panel::Debugger);
        self.debugger.reveal_actor(&live, actor, line, column);
    }

    pub(crate) fn reveal_style_sheet(&mut self, resource: &str, line: u32) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.select(Panel::StyleEditor);
        self.style_editor.reveal(&live, resource, line);
    }

    pub(crate) fn reveal_node(&mut self, actor: &browser_devtools::ActorId) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.select(Panel::Inspector);
        self.inspector.reveal_actor(&live, actor);
    }

    pub(crate) fn highlight_node(&mut self, actor: Option<&browser_devtools::ActorId>) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.inspector.highlight(&live, actor);
    }

    pub(crate) fn evaluate_in_console(&mut self, expression: &str) {
        let Some(live) = self.live.clone() else {
            return;
        };
        if *self.panel != Panel::Console && !*self.split_console {
            self.select(Panel::Console);
        }
        let selected = self.inspector.selected_actor();
        let frame = self.debugger.selected_frame_actor();
        self.console
            .evaluate_text(&live, expression, selected, frame);
    }

    pub(crate) fn store_global(&mut self, object: &browser_devtools::ActorId) {
        let Some(live) = self.live.clone() else {
            return;
        };
        self.console.store_global(&live, object);
    }
}
