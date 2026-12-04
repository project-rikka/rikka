mod sweep;

use sweep::{entry_names_stay_inside, link_targets_stay_inside};

const LONGEST: u32 = 8;

#[test]
fn no_entry_name_up_to_eight_characters_escapes() {
    entry_names_stay_inside(LONGEST);
}

#[test]
fn no_link_target_up_to_eight_characters_leaves_the_destination() {
    link_targets_stay_inside(LONGEST);
}
