use browser_store::{WindowBounds, WindowState};

use crate::Model;
use crate::page::LivePage;

impl<L: LivePage> Model<L> {
    pub fn last_window(&self) -> Option<WindowState> {
        let layout = match self.windows.main() {
            Some(main) => self.windows.get(main)?,
            None => self
                .windows
                .iter()
                .find(|layout| !layout.private && !layout.little)?,
        };
        Some(WindowState {
            active_space: layout.space(),
            bounds: layout.geometry.map(|geometry| WindowBounds {
                width: geometry.width,
                height: geometry.height,
            }),
            maximized: layout.geometry.is_some_and(|geometry| geometry.maximized),
        })
    }
}
