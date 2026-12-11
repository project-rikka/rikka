use animator_look::world::{LightAnchor, LightFrame, LightLook, LightPlacement};
use rikka_model::glam::{Mat4, Quat, Vec3};
use rikka_renderer_3d::EmitterShape;
use rikka_shader_graph::NodeId;

#[derive(Clone, Debug, PartialEq)]
pub struct EmitterMark {
    pub node: Vec<NodeId>,
    pub shape: EmitterShape,
    pub transform: Mat4,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EmitterMarks {
    pub view_projection: Mat4,
    pub marks: Vec<EmitterMark>,
}

impl EmitterMarks {
    #[must_use]
    pub fn of(&self, node: &[NodeId]) -> Option<&EmitterMark> {
        self.marks.iter().find(|mark| mark.node == node)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightMark {
    pub look: LightLook,
    pub frame: LightFrame,
    pub holder: Option<Mat4>,
}

impl LightMark {
    #[must_use]
    pub fn space(&self) -> Mat4 {
        self.holder.unwrap_or(Mat4::IDENTITY)
    }

    #[must_use]
    pub fn turn(&self) -> Quat {
        self.space().to_scale_rotation_translation().1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightMarks {
    pub view_projection: Mat4,
    pub eye: Vec3,
    pub focus: Vec3,
    pub marks: Vec<LightMark>,
}

impl LightMarks {
    #[must_use]
    pub fn of(&self, node: &[NodeId]) -> Option<&LightMark> {
        self.marks.iter().find(|mark| mark.look.node == node)
    }

    #[must_use]
    pub fn placement(&self, mark: &LightMark) -> LightPlacement {
        let placement = mark.look.placement(self.focus, self.eye);
        match (mark.look.anchor, mark.holder) {
            (LightAnchor::Placed, _) | (_, None) => placement,
            (_, Some(holder)) => placement.seen_from(holder),
        }
    }

    #[must_use]
    pub fn in_front(&self) -> LightPlacement {
        LightPlacement::in_front(self.eye, self.focus)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightDraft {
    pub node: NodeId,
    pub frame: u32,
    pub placement: LightPlacement,
}
