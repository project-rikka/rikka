use std::collections::VecDeque;

use rikka_renderer::{OffscreenTarget, Renderer, TexelRect, Transform};
use rikka_types::Rect;

const REMEMBERED_FRAMES: usize = 4;

pub(crate) struct Staging {
    pub(crate) target: OffscreenTarget,
    frame: u64,
    history: VecDeque<Drawn>,
}

struct Drawn {
    frame: u64,
    areas: Vec<TexelRect>,
}

impl Staging {
    pub(crate) fn sized<'a>(
        slot: &'a mut Option<Staging>,
        renderer: &mut Renderer,
        visible: (u32, u32),
        transform: Transform,
    ) -> rikka_renderer::Result<&'a mut Staging> {
        let size = (visible.0.max(1), visible.1.max(1));
        let staging = match slot.take() {
            Some(staging) if staging.size() == size => staging,
            previous => {
                let mut target = renderer.create_target(size.0, size.1)?;
                target.set_transform(transform);
                Staging {
                    target,
                    frame: previous.map_or(0, |previous| previous.frame),
                    history: VecDeque::new(),
                }
            }
        };
        Ok(slot.insert(staging))
    }

    pub(crate) fn missed(&self, written: Option<u64>) -> Vec<TexelRect> {
        let whole = || vec![TexelRect::new([0, 0], [self.size().0, self.size().1])];
        let Some(written) = written else {
            return whole();
        };
        if written >= self.frame {
            return Vec::new();
        }
        if self
            .history
            .front()
            .is_none_or(|oldest| oldest.frame > written + 1)
        {
            return whole();
        }
        let mut areas: Vec<TexelRect> = Vec::new();
        for drawn in self.history.iter().filter(|drawn| drawn.frame > written) {
            for area in &drawn.areas {
                if !areas.contains(area) {
                    areas.push(*area);
                }
            }
        }
        areas
    }

    pub(crate) fn drew(&mut self, damage: &[Rect]) -> u64 {
        self.frame += 1;
        self.history.push_back(Drawn {
            frame: self.frame,
            areas: damage
                .iter()
                .copied()
                .filter_map(TexelRect::covering)
                .collect(),
        });
        while self.history.len() > REMEMBERED_FRAMES {
            self.history.pop_front();
        }
        self.frame
    }

    fn size(&self) -> (u32, u32) {
        (self.target.width(), self.target.height())
    }
}
