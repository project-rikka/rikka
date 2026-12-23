use animator_cast::Subject;
use rikka_model::PartSlot;

pub trait WardrobeEditing {
    fn show_garments(&mut self, wearer: Subject, materials: &[String], shown: bool);
    fn toggle_outfit_keys(&mut self, wearer: Subject, materials: &[String]);
    fn assign_slot(&mut self, wearer: Subject, material: &str, slot: PartSlot);
    fn highlight_garments(&mut self, wearer: Subject, materials: &[String]);
}
