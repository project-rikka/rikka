use std::hash::Hash;
use std::time::{Duration, Instant};

use rikka_renderer::{Present, Renderer, Scene, Uploads};
use rikka_theme::Theme;
use rikka_types::Color;
use rikka_ui::{DragIcon, Element, Rendering, State, Ui};
use rikka_ui_host::{Embedder, Resources};

const PICTURE_POLL: Duration = Duration::from_millis(16);

pub(crate) struct Carried {
    ui: Ui,
    blank: Ui,
    shown: bool,
    scene: Scene,
    resources: Resources,
    uploads: Uploads,
}

impl Carried {
    pub(crate) fn new(renderer: &Renderer, icon: DragIcon, scale: f32) -> Self {
        let size = icon.size;
        let theme = icon.theme().clone();
        let mut ui = Ui::new(
            OutgoingDrag { icon },
            |carried: &OutgoingDrag| carried.icon.draw(),
            theme,
        );
        ui.set_background(Some(Color::TRANSPARENT));
        ui.set_viewport(size, scale);
        let mut blank = Ui::new((), |_: &()| Element::empty(), Theme::default());
        blank.set_background(Some(Color::TRANSPARENT));
        blank.set_viewport(size, scale);
        Self {
            ui,
            blank,
            shown: true,
            scene: Scene::new(),
            resources: Resources::new(),
            uploads: renderer.uploads(),
        }
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.shown
    }

    pub(crate) fn hide(&mut self) {
        self.shown = false;
        self.blank.request_frame();
    }

    pub(crate) fn wants_draw(&self) -> bool {
        self.drawn().needs_render() || self.scene.has_damage()
    }

    pub(crate) fn render(&mut self) -> &mut Scene {
        let drawn = match self.shown {
            true => &mut self.ui,
            false => &mut self.blank,
        };
        drawn.render(Rendering::new(&mut self.scene).resolving(&mut self.resources));
        &mut self.scene
    }

    fn drawn(&self) -> &Ui {
        match self.shown {
            true => &self.ui,
            false => &self.blank,
        }
    }

    fn settle_pictures(&mut self) {
        if let Some(frame) = self
            .resources
            .commit_shown(std::iter::once(&self.ui), &self.uploads)
        {
            frame.deliver(&mut self.ui, &mut self.scene);
        }
    }

    fn loads_pictures(&self) -> bool {
        self.resources.wants_commit()
    }
}

impl Drop for Carried {
    fn drop(&mut self) {
        self.resources.release(&self.uploads);
    }
}

pub(crate) trait Ghost {
    fn carried(&mut self) -> &mut Carried;

    fn wants_draw(&self) -> bool;

    fn draw(&mut self, renderer: &mut Renderer);
}

pub(crate) fn paint<K, S, W>(
    ghost: &mut impl Ghost,
    hosting: &mut Embedder<K, S, W>,
) -> Option<Instant>
where
    K: Eq + Hash + Clone + Send + 'static,
    W: Present,
{
    ghost.carried().settle_pictures();
    if ghost.wants_draw()
        && let Some(mut renderer) = hosting.renderer()
    {
        ghost.draw(&mut renderer);
    }
    ghost
        .carried()
        .loads_pictures()
        .then(|| Instant::now() + PICTURE_POLL)
}

#[derive(State)]
struct OutgoingDrag {
    icon: DragIcon,
}
