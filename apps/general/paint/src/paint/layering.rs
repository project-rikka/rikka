use std::path::PathBuf;

use paint_document::{LayerId, Placement};
use rikka_app::prelude::*;
use rikka_dialog::Chooser;

use super::Paint;
use crate::session::TransformLayer;
use crate::tab::{Layering, Tab};

impl Paint {
    pub(crate) fn can_arrange(&self, order: Layering) -> bool {
        self.unsaved_prompt.is_none()
            && self
                .active_tab()
                .is_some_and(|tab| tab.layering(order).is_some())
    }

    pub(crate) fn arrange(&mut self, order: Layering) {
        self.edit(|tab| tab.arrange(order));
    }

    pub(crate) fn can_restyle(&self) -> bool {
        self.unsaved_prompt.is_none() && self.active_tab().is_some_and(Tab::restyles)
    }

    pub(crate) fn transforms_layer(&self) -> bool {
        self.develops() && self.can_restyle()
    }

    pub(super) fn center_transform(&self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let Some(layer) = tab.active_layer().map(|layer| layer.id) else {
            return;
        };
        let sender = self.sender.clone();
        tab.read(move |view| match view.document.layer_extent(layer) {
            Ok(Some(extent)) => {
                let _ = sender.send(move |paint: &mut Paint| {
                    paint.tune(|layer: &mut TransformLayer| layer.center_on(extent));
                });
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "failed to find the layer's pixels"),
        });
    }

    pub(crate) fn choose_placed_images(&mut self) {
        let Some(tab) = self.active_tab().map(Tab::id) else {
            return;
        };
        self.choose_pictures(
            Chooser::open(tr!("paint.place.title").to_string())
                .accept_label(tr!("paint.place.accept").to_string())
                .multiple(true),
            move |paint: &mut Paint, paths| paint.place_images(tab, paths),
        );
    }

    fn place_images(&mut self, tab: u64, paths: Vec<PathBuf>) {
        if self.unsaved_prompt.is_some() {
            return;
        }
        if let Some(tab) = self.tab_mut(tab) {
            tab.place_images(paths);
        }
    }

    pub(crate) fn aim_layer(&mut self, aim: Option<Placement>) {
        if !self.active_tab_mut().is_some_and(|tab| tab.aim_at(aim)) {
            skip_view();
        }
    }

    pub(crate) fn drop_layer(&mut self, layer: LayerId, to: Placement) {
        self.edit(|tab| tab.drop_layer(layer, to));
    }

    pub(crate) fn open_layer_menu(&mut self, layer: LayerId, at: Point) {
        self.edit(|tab| tab.open_layer_menu(layer, at));
    }

    pub(crate) fn close_layer_menu(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.close_layer_menu();
        }
    }
}
