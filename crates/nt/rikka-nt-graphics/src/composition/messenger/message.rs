use rikka_nt_motion::{Kind, Quantity};

#[derive(Clone, Debug)]
pub(in crate::composition) struct Message(Vec<u8>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::composition) enum Ending {
    Completed = 1,
    Stopped = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::composition) enum TrackerPhase {
    Idle,
    Inertia,
    CustomAnimation,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::composition) struct Rest {
    pub(in crate::composition) natural: [f32; 3],
    pub(in crate::composition) modified: [f32; 3],
    pub(in crate::composition) is_position_modified: bool,
    pub(in crate::composition) is_scale_modified: bool,
    pub(in crate::composition) speeds: [f32; 3],
}

impl Rest {
    pub(in crate::composition) fn with_still_parts(
        mut self,
        is_still: impl Fn(usize) -> bool,
        values: [f32; 3],
    ) -> Self {
        for (part, value) in values.into_iter().enumerate() {
            if is_still(part) {
                self.natural[part] = value;
                self.modified[part] = value;
                self.speeds[part] = 0.0;
            }
        }
        self
    }
}

fn numbers(numbers: &[f32]) -> Vec<u8> {
    numbers
        .iter()
        .flat_map(|number| number.to_le_bytes())
        .collect()
}

const WORD_LEN: usize = 4;

impl Message {
    fn new(interface: u16, function: u16) -> Self {
        let mut bytes = vec![0; WORD_LEN];
        bytes.extend(interface.to_le_bytes());
        bytes.extend(function.to_le_bytes());
        Self(bytes).counted()
    }

    fn with(mut self, argument: &[u8]) -> Self {
        self.0.extend((argument.len() as u32).to_le_bytes());
        self.0.extend(argument);
        let len = self.0.len().next_multiple_of(WORD_LEN);
        self.0.resize(len, 0);
        self.counted()
    }

    fn counted(mut self) -> Self {
        let words = (self.0.len() / WORD_LEN) as u32;
        self.0[..WORD_LEN].copy_from_slice(&words.to_le_bytes());
        self
    }

    pub(in crate::composition) fn animation_ended(ending: Ending, value: &Quantity) -> Self {
        const ANIMATIONS: u16 = 0;
        Self::new(ANIMATIONS, function_for(value.kind()))
            .with(&(ending as u32).to_le_bytes())
            .with(&value.to_bytes())
    }

    pub(in crate::composition) fn property_changed(property: u32, value: &Quantity) -> Self {
        const PROPERTIES: u16 = 11;
        let function = match value.kind() {
            Kind::Scalar => 0,
            Kind::Boolean => 1,
            kind => function_for(kind),
        };
        Self::new(PROPERTIES, function)
            .with(&property.to_le_bytes())
            .with(&value.to_bytes())
    }

    pub(in crate::composition) fn effects_ready() -> Self {
        const EFFECTS: u16 = 5;
        Self::new(EFFECTS, 0)
    }

    fn of_tracker(function: u16) -> Self {
        const TRACKERS: u16 = 8;
        Self::new(TRACKERS, function)
    }

    pub(in crate::composition) fn tracker_moved(
        position: [f32; 3],
        scale: f32,
        request: i32,
    ) -> Self {
        Self::of_tracker(0)
            .with(&numbers(&position))
            .with(&scale.to_le_bytes())
            .with(&request.to_le_bytes())
    }

    pub(in crate::composition) fn tracker_glides(rest: &Rest, request: i32, is_led: bool) -> Self {
        let place = |message: Self, [x, y, _]: [f32; 3]| message.with(&numbers(&[x, y, 0.0]));
        let scale = |message: Self, [_, _, scale]: [f32; 3]| message.with(&scale.to_le_bytes());
        let speeds = scale(place(Self::of_tracker(1), rest.speeds), rest.speeds);
        let natural = scale(place(speeds, rest.natural), rest.natural);
        let modified = place(natural, rest.modified).with(&[rest.is_position_modified.into()]);
        scale(modified, rest.modified)
            .with(&[rest.is_scale_modified.into()])
            .with(&[true.into()])
            .with(&request.to_le_bytes())
            .with(&[is_led.into()])
    }

    pub(in crate::composition) fn tracker_entered(
        phase: TrackerPhase,
        request: i32,
        is_led: bool,
    ) -> Self {
        let function = match phase {
            TrackerPhase::Idle => 3,
            TrackerPhase::CustomAnimation => 5,
            TrackerPhase::Inertia => 1,
        };
        Self::of_tracker(function)
            .with(&request.to_le_bytes())
            .with(&[is_led.into()])
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

fn function_for(kind: Kind) -> u16 {
    match kind {
        Kind::Boolean => 0,
        Kind::Scalar => 1,
        Kind::Vector2 => 2,
        Kind::Vector3 => 3,
        Kind::Vector4 => 4,
        Kind::Color => 5,
        Kind::Quaternion => 6,
        Kind::Matrix3x2 => 7,
        Kind::Matrix4x4 => 8,
    }
}
