mod accessories;
mod bones;
mod camera;
mod dialog;
mod figures;
mod frames;
mod playing;
mod pose;
mod world;

pub(crate) use dialog::{Affine, Correction, MmdDialog, Numeric, Reach, Scaling};
pub(crate) use frames::{Column, Kind};

use animator_library_browser::Shelving;

use animator_cast::{BoneTool, MmdPlace, Subject};
use animator_mmd_layout::{Console, Lamp, MmdControls, SelfShadow, Stand};
use animator_preferences::Layout;
use animator_stage::Local;
use rikka_app::prelude::*;
use rikka_model::mmd::VmdCurve;
use rikka_ui::StateAccess;

use crate::animator::Animator;
use crate::animator::curves::Curves;

const RESTING_FRAMES: f32 = 0.34;

#[derive(Clone, Debug, PartialEq)]
struct PoseClip {
    bones: Vec<(String, Local)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drafted<T> {
    frame: u32,
    value: T,
}

#[derive(Debug)]
pub(crate) struct Mmd {
    controls: MmdControls,
    pose: Option<PoseClip>,
    curve: Option<VmdCurve>,
    lamp: Option<Drafted<Lamp>>,
    shadow: Option<Drafted<SelfShadow>>,
    dialog: Option<MmdDialog>,
    frames: Ratio,
}

impl Default for Mmd {
    fn default() -> Self {
        Self {
            controls: MmdControls::default(),
            pose: None,
            curve: None,
            lamp: None,
            shadow: None,
            dialog: None,
            frames: Ratio::new(RESTING_FRAMES),
        }
    }
}

impl Animator {
    pub(crate) fn layout(&self) -> Layout {
        self.layout
    }

    pub(crate) fn toggle_layout(&mut self) {
        let layout = match self.layout {
            Layout::Studio => Layout::Mmd,
            Layout::Mmd => Layout::Studio,
        };
        with_animation(rikka_ui::Motion::Standard, || {
            self.layout = layout;
            self.inspecting = layout == Layout::Studio;
        });
        if layout == Layout::Mmd && self.is_library_open() {
            self.toggle_library();
        }
        self.preferences.keep_layout(layout);
        self.drop_world_drafts();
    }

    pub(crate) fn is_mmd(&self) -> bool {
        self.layout == Layout::Mmd
    }

    pub(crate) fn bone_tool(&self) -> Option<BoneTool> {
        self.is_mmd().then_some(self.mmd.controls.tool)
    }

    pub(crate) fn mmd_dialog(&self) -> Option<&MmdDialog> {
        self.mmd.dialog.as_ref()
    }

    pub(crate) fn mmd_dialog_mut(&mut self) -> Option<&mut MmdDialog> {
        self.mmd.dialog.as_mut()
    }

    pub(crate) fn open_mmd_dialog(&mut self, dialog: MmdDialog) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
        self.mmd.dialog = Some(dialog);
    }

    pub(crate) fn close_mmd_dialog(&mut self) {
        self.mmd.dialog = None;
    }

    pub(super) fn fresh_curves(&self) -> Curves {
        match self.is_mmd() && !self.mmd.controls.auto_curve {
            true => Curves::default(),
            false => self.curves,
        }
    }

    pub(super) fn registers_physics_off(&self) -> bool {
        self.is_mmd() && !self.mmd.controls.physics_keys
    }

    pub(crate) fn stand(&self) -> Stand {
        match self.subject {
            Some(Subject::Figure(_)) => Stand::Model,
            _ => Stand::Camera,
        }
    }

    pub(crate) fn set_bone_tool(&mut self, tool: BoneTool) {
        self.mmd.controls.tool = tool;
    }

    pub(crate) fn toggle_auto_curve(&mut self) {
        self.mmd.controls.auto_curve = !self.mmd.controls.auto_curve;
    }

    pub(crate) fn open_ground_shadow(&mut self) {
        let brightness = self.ground_brightness();
        self.open_mmd_dialog(MmdDialog::GroundShadow(brightness));
    }

    pub(crate) fn frame_split(&self) -> &Ratio {
        &self.mmd.frames
    }
}

pub(crate) fn console<'a>(
    access: &'a mut StateAccess<'_>,
) -> Option<&'a mut (dyn Console + 'static)> {
    access
        .get::<Animator>()
        .map(|animator| animator as &mut (dyn Console + 'static))
}

pub(crate) fn place_of(local: Local) -> MmdPlace {
    MmdPlace::of(local.translation, local.rotation)
}

pub(crate) fn local_of(place: MmdPlace) -> Local {
    let (translation, rotation) = place.local();
    Local {
        translation,
        rotation,
    }
}
