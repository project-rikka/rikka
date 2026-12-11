use animator_screen::Slots;

#[test]
fn slots_stay_with_their_sources_across_frames() {
    let mut slots = Slots::new(3);
    assert_eq!(slots.assign(&["a", "b"]), [Some(0), Some(1)]);
    assert_eq!(
        slots.assign(&["b", "c", "b"]),
        [Some(1), Some(0), Some(1)],
        "b keeps its slot, a's freed slot goes to c, duplicates share"
    );
    assert_eq!(
        slots.assign(&["c", "b", "d", "e"]),
        [Some(0), Some(1), Some(2), None],
        "past the capacity a source gets no slot"
    );
    assert_eq!(slots.blank(), 3, "the blank slot lies past every slot");
    assert_eq!(slots.key(2), Some(&"d"));
    assert_eq!(slots.taken().count(), 3);
    assert!(slots.assign(&[]).is_empty());
    assert_eq!(
        slots.taken().count(),
        0,
        "unwanted sources free their slots"
    );
}
