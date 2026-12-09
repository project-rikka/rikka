use std::sync::Arc;

use rikka_model_core::Instance;

use crate::scene_source::{FigureMotion, SceneSource};

pub(crate) struct Figures {
    instances: Vec<Instance>,
    motions: Vec<FigureMotion>,
}

impl Figures {
    pub(crate) fn new(source: &dyn SceneSource) -> Figures {
        let instances: Vec<Instance> = source
            .layout()
            .figures
            .iter()
            .map(|figure| Instance::new(Arc::clone(&figure.model)))
            .collect();
        Figures {
            motions: vec![FigureMotion::Moving; instances.len()],
            instances,
        }
    }

    pub(crate) fn instances(&self) -> &[Instance] {
        &self.instances
    }

    pub(crate) fn wake_figures(&mut self) {
        self.motions.fill(FigureMotion::Moving);
    }

    pub(crate) fn pose(&mut self, source: &dyn SceneSource, time: f32) {
        source.pose(time, &mut self.instances, &mut self.motions);
    }
}
