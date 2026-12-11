use animator_body::{Panel, Side};
use animator_cast::frame_of;
use animator_fluid::{EmitterSection, EmitterSetting};
use animator_look::{GraphRef, LookGroup};
use animator_motion::Part;
use rikka_i18n::{Label, tr};

use crate::dope::Names;

pub(crate) fn clock(time: f32) -> String {
    animator_ui::frame_clock(frame_of(time))
}

pub(crate) fn seconds(seconds: f32) -> Label {
    tr!(
        "animator.liquid.seconds",
        seconds = format!("{seconds:.2}").as_str()
    )
}

pub(crate) fn pin_lane(at: usize) -> Label {
    tr!("animator.hold.pin_lane", number = at as u32 + 1)
}

pub(crate) fn look_group(group: &LookGroup, title: Option<&str>) -> Label {
    match group {
        LookGroup::Node { graph, node, .. } => {
            let node = title.map_or_else(|| node.get().to_string(), str::to_owned);
            let node = node.as_str();
            match graph {
                GraphRef::World => tr!("animator.look.track.world", node = node),
                GraphRef::Composite => tr!("animator.look.track.composite", node = node),
                GraphRef::Material(material) => tr!(
                    "animator.look.track.material",
                    material = material.as_str(),
                    node = node
                ),
            }
        }
        LookGroup::Slot { figure, material } => tr!(
            "animator.look.track.slot",
            figure = figure.as_str(),
            number = material + 1
        ),
    }
}

impl Default for Names {
    fn default() -> Self {
        Self::new()
    }
}

impl Names {
    pub fn new() -> Names {
        Names {
            switches: tr!("animator.track.switches"),
            unlisted: tr!("animator.track.unlisted"),
            unmatched: tr!("animator.track.unmatched"),
            camera: tr!("animator.track.camera"),
            parts: tr!("animator.track.parts"),
            morphs: Panel::ALL.map(morph_group),
            part: Part::ALL.into_iter().map(animator_ui::part_label).collect(),
            sections: EmitterSection::ALL.into_iter().map(section).collect(),
            settings: EmitterSetting::ALL
                .iter()
                .copied()
                .map(animator_ui::emitter_setting_label)
                .collect(),
            pour: tr!("animator.track.pour"),
            wind: tr!("animator.track.wind"),
            winds: animator_wind::WindSetting::ALL
                .iter()
                .copied()
                .map(animator_ui::wind_setting_label)
                .collect(),
            placement: tr!("animator.track.placement"),
            props: animator_prop::PropSetting::ALL
                .iter()
                .copied()
                .map(animator_ui::prop_setting_label)
                .collect(),
            anchor: animator_ui::anchor_label(),
            outside_parents: animator_ui::outside_parent_label(),
            root: animator_ui::root_label(),
            follow: animator_ui::follow_label(),
            cut: animator_ui::cut_label(),
            outfit: animator_ui::outfit_label(),
            automation: tr!("animator.track.automation"),
            sounds: animator_sound::SoundSetting::ALL
                .iter()
                .copied()
                .map(animator_ui::sound_setting_label)
                .collect(),
            hands: Side::BOTH.map(animator_ui::holding_hand_label),
        }
    }
}

fn morph_group(panel: Panel) -> Label {
    match panel {
        Panel::Eyebrow => tr!("animator.track.morph_eyebrow"),
        Panel::Eye => tr!("animator.track.morph_eye"),
        Panel::Mouth => tr!("animator.track.morph_mouth"),
        Panel::Other => tr!("animator.track.morph_other"),
    }
}

fn section(section: EmitterSection) -> Label {
    tr!(&format!("animator.liquid.section.{}", section.id()))
}
