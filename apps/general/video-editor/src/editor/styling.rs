use rikka_app::prelude::*;
use video_editor_project::{Appearance, Camera, ClipId, Edit, Graphic, Redraw, Region, Treatment};

use super::VideoEditor;

pub(crate) trait Adjustable: Sized + 'static {
    fn selected(editor: &VideoEditor) -> Option<(ClipId, Self)>;

    fn appearance(self) -> Appearance;

    fn preview(editor: &mut VideoEditor, id: ClipId, styled: Self) {
        editor.live.show(id, styled.appearance());
    }
}

impl Adjustable for Graphic {
    fn selected(editor: &VideoEditor) -> Option<(ClipId, Graphic)> {
        editor.selected_graphic()
    }

    fn appearance(self) -> Appearance {
        Appearance::Graphic(self)
    }
}

impl Adjustable for Treatment {
    fn selected(editor: &VideoEditor) -> Option<(ClipId, Treatment)> {
        let clip = editor.selected_clip()?;
        Some((clip.id(), clip.treatment_at(editor.transport.frame())?))
    }

    fn appearance(self) -> Appearance {
        Appearance::Footage(self)
    }
}

impl Adjustable for Region {
    fn selected(editor: &VideoEditor) -> Option<(ClipId, Region)> {
        let clip = editor.selected_clip()?;
        let placement = clip.placement_at(editor.transport.frame());
        Some((clip.id(), clip.region()?.with_placement(placement)))
    }

    fn appearance(self) -> Appearance {
        Appearance::Region(self)
    }
}

impl Adjustable for Camera {
    fn selected(editor: &VideoEditor) -> Option<(ClipId, Camera)> {
        let clip = editor.selected_clip()?;
        Some((clip.id(), clip.camera_at(editor.transport.frame())?))
    }

    fn appearance(self) -> Appearance {
        Appearance::Camera(self)
    }

    fn preview(editor: &mut VideoEditor, id: ClipId, camera: Camera) {
        let at = editor.transport.frame();
        editor.preview_edit(&Edit::Redraw {
            changes: vec![(id, Appearance::Camera(camera))],
            by: Redraw::Style,
            at,
        });
    }
}

impl VideoEditor {
    pub(crate) fn restyle<S: Adjustable>(&mut self, change: impl FnOnce(&mut S)) {
        self.commit_text();
        let Some((id, mut styled)) = S::selected(self) else {
            return;
        };
        change(&mut styled);
        self.redraw(vec![(id, styled.appearance())], Redraw::Style);
    }

    pub(crate) fn preview_style<S: Adjustable>(&mut self, change: impl FnOnce(&mut S)) {
        let Some((id, mut styled)) = S::selected(self) else {
            skip_view();
            return;
        };
        change(&mut styled);
        S::preview(self, id, styled);
        skip_view();
    }
}
