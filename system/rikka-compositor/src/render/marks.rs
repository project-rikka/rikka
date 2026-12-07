use std::collections::HashMap;
use std::hash::Hash;

use rikka_compositor_geometry::{Physical, Rect};
use rikka_renderer::{Audience, Scene};

use super::depth::Depth;
use super::edge::{Edge, EdgeNode};

#[derive(Debug, Default)]
struct Mark {
    edge: EdgeNode,
    drawn: bool,
}

#[derive(Debug)]
pub(super) struct EdgeMarks<K> {
    marks: HashMap<K, Mark>,
}

impl<K> Default for EdgeMarks<K> {
    fn default() -> Self {
        Self {
            marks: HashMap::new(),
        }
    }
}

impl<K: Copy + Eq + Hash> EdgeMarks<K> {
    pub(super) fn begin(&mut self) {
        for mark in self.marks.values_mut() {
            mark.drawn = false;
        }
    }

    pub(super) fn show(
        &mut self,
        scene: &mut Scene,
        key: K,
        edge: Edge,
        depth: &mut Depth,
    ) -> Option<(Rect<i32, Physical>, f32)> {
        let mark = self.marks.entry(key).or_default();
        mark.edge.draw(scene, Some(edge), Audience::Everyone, depth);
        mark.drawn = true;
        mark.edge.bounds().map(|(rect, alpha, _)| (rect, alpha))
    }

    pub(super) fn finish(&mut self, scene: &mut Scene) {
        self.marks.retain(|_, mark| {
            if !mark.drawn {
                mark.edge.clear(scene);
            }
            mark.drawn
        });
    }
}
