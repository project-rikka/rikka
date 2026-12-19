use bilibili_api::{Aid, Bvid};

#[test]
fn bvid_and_aid_convert_both_ways() {
    let pairs = [
        (170_001, "BV17x411w7KC"),
        (455_017_605, "BV1Q541167Qg"),
        (882_584_971, "BV1mK4y1C7Bz"),
    ];
    for (aid, bvid) in pairs {
        assert_eq!(Bvid::from_aid(Aid::new(aid)).as_str(), bvid);
        assert_eq!(
            Bvid::parse(bvid).map(|bvid| bvid.to_aid()),
            Some(Aid::new(aid))
        );
    }
}

#[test]
fn malformed_bvids_are_refused() {
    for text in ["BV17x411w7K", "AV17x411w7KC", "BV17x411w7K0", ""] {
        assert_eq!(Bvid::parse(text), None, "{text}");
    }
}
