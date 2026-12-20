use rikka_types::{Fnv1a, fnv1a};

#[test]
fn fnv1a_matches_reference_vectors() {
    for (input, expected) in [
        (&b""[..], 0xcbf2_9ce4_8422_2325),
        (b"a", 0xaf63_dc4c_8601_ec8c),
        (b"foobar", 0x8594_4171_f739_67e8),
    ] {
        assert_eq!(fnv1a(input), expected, "{input:?}");
    }
    assert_eq!(
        Fnv1a::new().bytes(b"foo").bytes(b"bar").finish(),
        fnv1a(b"foobar")
    );
}
