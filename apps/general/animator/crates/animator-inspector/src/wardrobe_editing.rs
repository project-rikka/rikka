use animator_cast::Subject;
use animator_wardrobe::Slot;

pub trait WardrobeEditing {
    fn show_garments(&mut self, wearer: Subject, materials: &[String], shown: bool);
    fn toggle_outfit_keys(&mut self, wearer: Subject, materials: &[String]);
    fn assign_slot(&mut self, wearer: Subject, material: &str, slot: Slot);
    fn highlight_garments(&mut self, wearer: Subject, materials: &[String]);
}
