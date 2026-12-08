use browser_devtools::{ActorEvent, ProfilerSettings};
use rikka_app::prelude::*;

use crate::live::Live;
use crate::toolbox::Toolbox;

const ENTRIES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Preset {
    #[default]
    WebDeveloper,
    Platform,
    Graphics,
    Media,
    Networking,
    Power,
}

impl Preset {
    const ALL: [Preset; 6] = [
        Preset::WebDeveloper,
        Preset::Platform,
        Preset::Graphics,
        Preset::Media,
        Preset::Networking,
        Preset::Power,
    ];

    fn label(self) -> Label {
        match self {
            Preset::WebDeveloper => tr!("devtools.performance.web-developer"),
            Preset::Platform => tr!("devtools.performance.platform"),
            Preset::Graphics => tr!("devtools.performance.graphics"),
            Preset::Media => tr!("devtools.performance.media"),
            Preset::Networking => tr!("devtools.performance.networking"),
            Preset::Power => tr!("devtools.performance.power"),
        }
    }

    fn summary(self) -> Label {
        match self {
            Preset::WebDeveloper => tr!("devtools.performance.web-developer-summary"),
            Preset::Platform => tr!("devtools.performance.platform-summary"),
            Preset::Graphics => tr!("devtools.performance.graphics-summary"),
            Preset::Media => tr!("devtools.performance.media-summary"),
            Preset::Networking => tr!("devtools.performance.networking-summary"),
            Preset::Power => tr!("devtools.performance.power-summary"),
        }
    }

    fn settings(self, supported: &[String]) -> ProfilerSettings {
        let (interval, features, threads): (f64, &[&str], &[&str]) = match self {
            Preset::WebDeveloper => (
                1.0,
                &["screenshots", "js", "cpu", "memory"],
                &["GeckoMain", "Compositor", "Renderer", "DOM Worker"],
            ),
            Preset::Platform => (
                1.0,
                &[
                    "screenshots",
                    "js",
                    "stackwalk",
                    "cpu",
                    "processcpu",
                    "memory",
                ],
                &[
                    "GeckoMain",
                    "Compositor",
                    "Renderer",
                    "SwComposite",
                    "DOM Worker",
                ],
            ),
            Preset::Graphics => (
                1.0,
                &["stackwalk", "js", "cpu", "processcpu", "memory"],
                &[
                    "GeckoMain",
                    "Compositor",
                    "Renderer",
                    "SwComposite",
                    "RenderBackend",
                    "GlyphRasterizer",
                    "SceneBuilder",
                    "WrWorker",
                    "CanvasWorkers",
                    "TextureUpdate",
                ],
            ),
            Preset::Media => (
                1.0,
                &[
                    "js",
                    "stackwalk",
                    "cpu",
                    "audiocallbacktracer",
                    "ipcmessages",
                    "processcpu",
                ],
                &[
                    "cubeb",
                    "audio",
                    "BackgroundThreadPool",
                    "camera",
                    "capture",
                    "Compositor",
                    "decoder",
                    "GeckoMain",
                    "gmp",
                    "graph",
                    "grph",
                    "IPDL Background",
                    "media",
                    "ModuleProcessThread",
                    "PacerThread",
                    "RemVidChild",
                    "RenderBackend",
                    "Renderer",
                    "Socket Thread",
                    "SwComposite",
                    "webrtc",
                ],
            ),
            Preset::Networking => (
                1.0,
                &[
                    "screenshots",
                    "js",
                    "stackwalk",
                    "cpu",
                    "processcpu",
                    "bandwidth",
                    "memory",
                ],
                &[
                    "Compositor",
                    "DNS Resolver",
                    "DOM Worker",
                    "GeckoMain",
                    "Renderer",
                    "Socket Thread",
                    "StreamTrans",
                    "SwComposite",
                    "TRR Background",
                ],
            ),
            Preset::Power => (
                10.0,
                &[
                    "screenshots",
                    "markersallthreads",
                    "power",
                    "nostacksampling",
                    "processcpu",
                    "cpu",
                    "cpuallthreads",
                ],
                &["GeckoMain", "Renderer"],
            ),
        };
        ProfilerSettings {
            entries: ENTRIES,
            interval,
            features: features
                .iter()
                .filter(|feature| {
                    supported.is_empty() || supported.iter().any(|known| known == *feature)
                })
                .map(|feature| (*feature).to_owned())
                .collect(),
            threads: threads.iter().map(|thread| (*thread).to_owned()).collect(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Recording {
    #[default]
    Idle,
    Starting,
    Running,
    Capturing,
    Unsupported,
}

#[derive(State)]
pub(crate) struct PerformancePanel {
    #[untracked]
    supported: Vec<String>,
    preset: Tracked<Preset>,
    recording: Tracked<Recording>,
}

impl PerformancePanel {
    pub(crate) fn new() -> PerformancePanel {
        PerformancePanel {
            supported: Vec::new(),
            preset: Tracked::new(Preset::WebDeveloper),
            recording: Tracked::new(Recording::Idle),
        }
    }

    pub(crate) fn shown(&mut self, live: &Live) {
        let Some(perf) = live.perf() else {
            self.recording.set(Recording::Unsupported);
            return;
        };
        let supported = perf.is_supported();
        let features = perf.features();
        let active = perf.is_active();
        live.run(
            async move {
                Ok((
                    supported.await?,
                    features.await.unwrap_or_default(),
                    active.await.unwrap_or(false),
                ))
            },
            |toolbox: &mut Toolbox, (supported, features, active): (bool, Vec<String>, bool)| {
                let panel = &mut toolbox.performance;
                panel.supported = features;
                panel.recording.set(match (supported, active) {
                    (false, _) => Recording::Unsupported,
                    (true, true) => Recording::Running,
                    (true, false) => Recording::Idle,
                });
            },
        );
    }

    pub(crate) fn event(&mut self, live: &Live, event: &ActorEvent) -> bool {
        let Some(perf) = live.perf() else {
            return false;
        };
        if *perf.actor() != event.actor {
            return false;
        }
        match event.kind.as_str() {
            "profiler-started" if *self.recording == Recording::Starting => {
                self.recording.set(Recording::Running)
            }
            "profiler-stopped" if *self.recording == Recording::Running => {
                self.recording.set(Recording::Idle)
            }
            _ => {}
        }
        true
    }

    fn start(&mut self, live: &Live) {
        let Some(perf) = live.perf() else {
            return;
        };
        self.recording.set(Recording::Starting);
        let settings = self.preset.settings(&self.supported);
        live.run(
            perf.start(&settings),
            |toolbox: &mut Toolbox, started: bool| {
                toolbox.performance.recording.set(match started {
                    true => Recording::Running,
                    false => Recording::Idle,
                });
            },
        );
    }

    fn capture(&mut self, live: &Live) {
        let Some(tools) = live.tools() else {
            return;
        };
        self.recording.set(Recording::Capturing);
        live.run(
            tools.capture_profile(),
            |toolbox: &mut Toolbox, gzipped: String| {
                toolbox.performance.recording.set(Recording::Idle);
                toolbox.host().show_profile(toolbox.key(), gzipped);
            },
        );
    }

    fn discard(&mut self, live: &Live) {
        let Some(perf) = live.perf() else {
            return;
        };
        live.run(perf.discard(), |toolbox: &mut Toolbox, ()| {
            toolbox.performance.recording.set(Recording::Idle)
        });
    }
}

pub(crate) fn view(panel: &PerformancePanel) -> Element {
    let recording = (*panel.recording).clone();
    let preset = *panel.preset;
    if recording == Recording::Unsupported {
        return status_page(
            MaterialSymbol::SPEED,
            tr!("devtools.performance.unsupported"),
        )
        .any();
    }
    let action = match recording {
        Recording::Idle => button(text(tr!("devtools.performance.start")))
            .primary()
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.performance.start(&live);
                }
            })
            .any(),
        Recording::Starting => button(text(tr!("devtools.performance.starting")))
            .primary()
            .loading(true)
            .any(),
        Recording::Running => row_of([
            button(text(tr!("devtools.performance.capture")))
                .primary()
                .on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.performance.capture(&live);
                    }
                })
                .any(),
            button(text(tr!("devtools.performance.discard")))
                .secondary()
                .on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.performance.discard(&live);
                    }
                })
                .any(),
        ])
        .gap(Space::SNUG)
        .any(),
        Recording::Capturing => button(text(tr!("devtools.performance.capturing")))
            .primary()
            .loading(true)
            .any(),
        Recording::Unsupported => spacer().any(),
    };
    let idle = recording == Recording::Idle;
    let presets = combo(
        Preset::ALL
            .iter()
            .position(|candidate| *candidate == preset),
    )
    .options(Preset::ALL.map(Preset::label))
    .enabled(idle)
    .on_select(|toolbox: &mut Toolbox, index: usize| {
        if let Some(preset) = Preset::ALL.get(index) {
            toolbox.performance.preset.set(*preset);
        }
    })
    .width(260.0);
    container(
        column_of([
            icon(MaterialSymbol::SPEED)
                .extent(Length::px(40.0))
                .color(palette().accent)
                .any(),
            text(tr!("devtools.performance.title")).title().any(),
            text(tr!("devtools.performance.description"))
                .muted()
                .align(TextAlign::Center)
                .max_width(520.0)
                .any(),
            presets.any(),
            text(preset.summary())
                .caption()
                .muted()
                .align(TextAlign::Center)
                .max_width(520.0)
                .any(),
            motion::swap(("recording", format!("{recording:?}")), action),
        ])
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .center()
    .padding(Space::WIDE)
    .fill()
    .any()
}
