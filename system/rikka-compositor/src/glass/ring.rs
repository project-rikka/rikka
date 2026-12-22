use rikka_renderer::Framed;
use rikka_types::{Rect, RoundedRect};

const TOUCH: f32 = 1.0;

const TOP: usize = 0;
const RIGHT: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;

const TOP_LEFT: usize = 0;
const TOP_RIGHT: usize = 1;
const BOTTOM_RIGHT: usize = 2;
const BOTTOM_LEFT: usize = 3;

#[derive(Debug, Clone, Copy)]
pub(super) struct Ring {
    pub(super) framed: Framed,
    bands: [Rect; 4],
    screen: Rect,
}

impl Ring {
    pub(super) fn around(screen: Rect, panes: &[RoundedRect], radius: f32) -> Option<Ring> {
        let reached = screen.inflate(TOUCH);
        let band = |wide: bool, touches: &dyn Fn(Rect) -> bool| {
            panes
                .iter()
                .filter(|pane| pane.radii.max() <= 0.0 && reached.contains_rect(&pane.rect))
                .map(|pane| pane.rect)
                .filter(|rect| (rect.width() > rect.height()) == wide && touches(*rect))
                .max_by(|a, b| a.size.area().total_cmp(&b.size.area()))
        };
        let bands = [
            band(true, &|rect| rect.min_y() <= screen.min_y() + TOUCH)?,
            band(false, &|rect| rect.max_x() >= screen.max_x() - TOUCH)?,
            band(true, &|rect| rect.max_y() >= screen.max_y() - TOUCH)?,
            band(false, &|rect| rect.min_x() <= screen.min_x() + TOUCH)?,
        ];
        Some(Ring {
            framed: Framed::new(bands, radius)?,
            bands,
            screen,
        })
    }

    pub(super) fn holds(&self, pane: RoundedRect) -> bool {
        self.bands.contains(&pane.rect)
    }

    pub(super) fn fillets_of(
        &self,
        pane: RoundedRect,
    ) -> impl Iterator<Item = (Rect, RoundedRect)> + use<> {
        let level = self.bands[TOP].width() >= self.screen.width() - TOUCH;
        let corners = match self.bands.iter().position(|band| *band == pane.rect) {
            Some(TOP) if level => Some([TOP_LEFT, TOP_RIGHT]),
            Some(BOTTOM) if level => Some([BOTTOM_RIGHT, BOTTOM_LEFT]),
            Some(RIGHT) if !level => Some([TOP_RIGHT, BOTTOM_RIGHT]),
            Some(LEFT) if !level => Some([BOTTOM_LEFT, TOP_LEFT]),
            _ => None,
        };
        let fillets = self.framed.fillets();
        corners
            .into_iter()
            .flatten()
            .map(move |corner| fillets[corner])
            .filter(|(square, _)| !square.is_empty())
    }
}
