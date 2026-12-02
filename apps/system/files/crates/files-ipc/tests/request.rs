use files_core::Location;
use files_ipc::Reveal;

#[test]
fn foreign_items_do_not_block_selection() {
    let reveal = Reveal::Items(vec![
        Location::from_path("/etc/hostname"),
        Location::from_path("/etc/hosts"),
        Location::from_path("/tmp/elsewhere"),
    ]);

    let (folder, selected) = reveal.destination().expect("destination");

    assert_eq!(folder, Location::from_path("/etc"));
    assert_eq!(selected.len(), 2);
}
