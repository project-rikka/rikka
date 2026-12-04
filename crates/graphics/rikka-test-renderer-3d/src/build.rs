use std::sync::mpsc;
use std::time::{Duration, Instant};

use rikka_renderer_3d::{MaterialTemplate, TemplateReadiness};

const OPTIMIZED_BUILD: Duration = Duration::from_secs(120);

pub fn built<T>(template: &MaterialTemplate, mut draw: impl FnMut() -> T) -> T {
    let deadline = Instant::now() + OPTIMIZED_BUILD;
    loop {
        let (stepped, step) = mpsc::channel();
        let readiness = template.watch(move || {
            let _ = stepped.send(());
        });
        let drawn = draw();
        match readiness {
            TemplateReadiness::Built => return drawn,
            TemplateReadiness::Failed(error) => panic!("the optimized build failed: {error}"),
            TemplateReadiness::Pending | TemplateReadiness::Drawable => {}
        }
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            step.recv_timeout(left).is_ok(),
            "{} never finished building",
            template.name()
        );
    }
}
