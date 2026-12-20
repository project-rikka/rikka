pub(crate) const BLOCK: &str = "block";
const BLOCK_WEAK: &str = "block-weak";
pub(crate) const LID: &str = "handle-lid-switch";
pub(crate) const IDLE: &str = "idle";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holder {
    pub who: String,
    pub why: String,
    pub lid: bool,
    pub idle: bool,
}

pub(crate) fn holders_of(inhibitors: Vec<rikka_bus::login::Inhibitor>) -> Vec<Holder> {
    inhibitors
        .into_iter()
        .filter(|(_, _, _, mode, _, _)| [BLOCK, BLOCK_WEAK].contains(&mode.as_str()))
        .filter_map(|(what, who, why, _, _, _)| {
            let held = |name| what.split(':').any(|part| part == name);
            let holder = Holder {
                lid: held(LID),
                idle: held(IDLE),
                who,
                why,
            };
            (holder.lid || holder.idle).then_some(holder)
        })
        .collect()
}
