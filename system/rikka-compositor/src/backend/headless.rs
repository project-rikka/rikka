use std::fmt;
use std::time::{Duration, Instant};

use rikka_compositor_input::DeviceSettings;
use rikka_compositor_reactor::{Reactor, Token};
use rikka_compositor_surface::{Presentation, PresentationKind, Refresh};
use rikka_compositor_types::{OutputId, OutputScale};
use rikka_renderer::{OffscreenTarget, Renderer};
use tracing::Level;

use super::{Backend, Extent};
use crate::error::{Error, Result};
use crate::outputs::{Head, Mode, OutputConfig, Outputs};
use crate::programs::COMPOSITOR;
use crate::render::{Snapshot, monotonic};
use crate::state::{Compositor, Parts};

pub(crate) struct Headless {
    reactor: Reactor<Compositor>,
    renderer: Renderer,
    screens: Vec<Screen>,
}

#[derive(Debug)]
struct Screen {
    output: OutputId,
    mode: Mode,
    target: Option<OffscreenTarget>,
    drawn: Option<Instant>,
    due: Option<Token>,
    sequence: u64,
}

impl Headless {
    pub(crate) fn start(
        reactor: &Reactor<Compositor>,
        outputs: &mut Outputs,
        extents: &[Extent],
        millihertz: u32,
    ) -> Result<Self> {
        let renderer = Renderer::new(
            &rikka_gpu::Gpu::builder()
                .app_name(COMPOSITOR)
                .upload_queue()
                .build()
                .map_err(Error::Renderer)?,
        )
        .map_err(Error::Renderer)?;
        let screens = extents
            .iter()
            .enumerate()
            .map(|(index, extent)| Screen::connect(outputs, index, extent.clamped(), millihertz))
            .collect();
        Ok(Self {
            reactor: reactor.clone(),
            renderer,
            screens,
        })
    }

    fn frame(compositor: &mut Compositor, output: OutputId) {
        if let Some((headless, mut parts)) = compositor.backend::<Headless>()
            && let Some(screen) = screen_mut(&mut headless.screens, output)
        {
            screen.due = None;
            screen.draw(&mut headless.renderer, &mut parts);
        }
    }
}

fn screen_mut(screens: &mut [Screen], output: OutputId) -> Option<&mut Screen> {
    screens.iter_mut().find(|screen| screen.output == output)
}

impl Screen {
    fn connect(outputs: &mut Outputs, index: usize, extent: Extent, millihertz: u32) -> Self {
        let mode = Mode {
            width: extent.width,
            height: extent.height,
            refresh: millihertz,
        };
        let output = outputs.connect(Head {
            name: format!("headless-{index}"),
            make: "Rikka".to_owned(),
            model: "Headless".to_owned(),
            serial: None,
            size_mm: (0, 0),
            modes: vec![mode],
            scale: OutputScale::ONE,
            hdr: None,
            built_in: false,
        });
        Self {
            output,
            mode,
            target: None,
            drawn: None,
            due: None,
            sequence: 0,
        }
    }

    fn draw(&mut self, renderer: &mut Renderer, parts: &mut Parts<'_>) {
        let Some(target) = &mut self.target else {
            return;
        };
        let started = Instant::now();
        self.drawn = Some(started);
        let Some(scene) = parts.compose(self.output, renderer) else {
            return;
        };
        let composed = started.elapsed();
        let rendered = match renderer.draw(scene, &mut *target) {
            Ok(drawn) => drawn.rendered(),
            Err(error) => {
                tracing::warn!("cannot render headless output: {error}");
                false
            }
        };
        let frame = renderer.submitted_frame();
        if rendered && tracing::enabled!(Level::TRACE) {
            parts.scenes.watch_frame(frame);
        }
        tracing::trace!(
            work = ?started.elapsed(),
            composed = ?composed,
            rendered,
            frame,
            "headless frame"
        );
        let presentation = Presentation {
            time: monotonic(),
            refresh: Refresh::Fixed(self.interval()),
            sequence: self.sequence + 1,
            flags: PresentationKind::empty(),
        };
        if rendered {
            self.sequence += 1;
        }
        parts.composited(self.output, frame, rendered, &presentation);
    }

    fn interval(&self) -> Duration {
        self.mode.interval()
    }
}

impl Backend for Headless {
    fn configure(&mut self, parts: &mut Parts<'_>, configs: &[(OutputId, OutputConfig)]) -> bool {
        let shows = |(output, config): &(OutputId, OutputConfig)| {
            self.screens
                .iter()
                .any(|screen| screen.output == *output && screen.mode == config.mode)
        };
        if !configs.iter().all(shows) {
            return false;
        }
        for (output, config) in configs {
            let Some(screen) = screen_mut(&mut self.screens, *output) else {
                continue;
            };
            if !config.enabled {
                screen.target = None;
                parts.scenes.forget(*output, &mut self.renderer);
                parts.outputs.apply(*output, *config);
                continue;
            }
            if screen.target.is_none() {
                match self
                    .renderer
                    .create_target(screen.mode.width, screen.mode.height)
                {
                    Ok(target) => screen.target = Some(target),
                    Err(error) => {
                        tracing::warn!("cannot create headless output: {error}");
                        return false;
                    }
                }
            }
            if let Some(target) = &mut screen.target {
                target.set_transform(config.transform);
            }
            parts.outputs.apply(
                *output,
                OutputConfig {
                    hdr: false,
                    ..*config
                },
            );
            parts.frames.request(*output);
        }
        true
    }

    fn schedule(&mut self, output: OutputId) {
        let Some(screen) = screen_mut(&mut self.screens, output)
            .filter(|screen| screen.due.is_none() && screen.target.is_some())
        else {
            return;
        };
        let now = Instant::now();
        let at = screen
            .drawn
            .map_or(now, |drawn| (drawn + screen.interval()).max(now));
        let due = self.reactor.timer(at, move |compositor: &mut Compositor| {
            Headless::frame(compositor, output);
        });
        screen.due = Some(due);
    }

    fn configure_devices(&mut self, _: DeviceSettings) {}

    fn gpu_reached(&mut self, finished: u64, at: Instant) {
        tracing::trace!(frame = finished, latency = ?at.elapsed(), "headless frame reached");
    }

    fn cursor_changed(&mut self, parts: &mut Parts<'_>) {
        for screen in &self.screens {
            parts.frames.request(screen.output);
        }
    }

    fn switches_vt(&self) -> bool {
        false
    }

    fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    fn snapshot(&mut self, output: OutputId) -> Option<Snapshot> {
        let target = screen_mut(&mut self.screens, output)?.target.as_mut()?;
        let (width, height) = (target.width(), target.height());
        match self.renderer.read_pixels(target) {
            Ok(pixels) => Some(Snapshot::new(width, height, pixels)),
            Err(error) => {
                tracing::warn!("cannot read back headless output: {error}");
                None
            }
        }
    }
}

impl fmt::Debug for Headless {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Headless")
            .field("screens", &self.screens)
            .finish_non_exhaustive()
    }
}
