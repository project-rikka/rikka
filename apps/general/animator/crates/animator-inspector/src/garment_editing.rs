use animator_cast::{FigureId, PropId};
use animator_garment::{Grip, Origin};
use rikka_model::PartSlot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeOff {
    HangOn(PropId),
    LayOn(PropId),
    LayOnFloor,
    Drop,
}

pub trait GarmentEditing {
    fn take_off(
        &mut self,
        figure: FigureId,
        materials: &[String],
        slot: PartSlot,
        how: TakeOff,
        origin: Origin,
    );
    fn settle_garment(&mut self, item: PropId);
    fn grip_garment(&mut self, item: PropId, grip: Grip);
    fn hang_garment(&mut self, item: PropId, on: PropId);
    fn reset_hang_point(&mut self, item: PropId);
    fn put_back_on(&mut self, item: PropId, keep: bool);
    fn is_settling(&self, item: PropId) -> bool;
    fn wearer_of(&self, item: PropId) -> Option<FigureId>;
}
