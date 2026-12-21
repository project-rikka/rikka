use rikka_types::framed;

#[test]
fn parts_follow_their_big_endian_lengths() {
    assert_eq!(
        framed(&[b"ab", b"", b"c"]),
        [
            0, 0, 0, 0, 0, 0, 0, 2, b'a', b'b', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
            b'c'
        ]
    );
}

#[test]
fn moving_a_boundary_changes_the_bytes() {
    assert_ne!(framed(&[b"ab", b"c"]), framed(&[b"a", b"bc"]));
    assert_ne!(framed(&[b"abc"]), framed(&[b"abc", b""]));
}
