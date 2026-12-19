use bilibili_api::sign::{WbiKeys, correspond_path, query_string};

fn params(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn wbi_signature_matches_reference() {
    let keys = WbiKeys::from_urls(
        "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
        "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png",
    )
    .expect("both keys are present");
    assert_eq!(keys.mixin(), "ea1db124af3c7062474693fa704f4ff8");
    let signed = keys.sign(
        &params(&[("foo", "114"), ("bar", "514"), ("zab", "1919810")]),
        1_702_204_169,
    );
    assert_eq!(
        query_string(&signed),
        "bar=514&foo=114&wts=1702204169&zab=1919810&w_rid=8f6f2b5b3d485fe1886cec6a0be8c5d4"
    );
}

#[test]
fn wbi_drops_reserved_characters_and_encodes_spaces() {
    let keys = WbiKeys::from_keys(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    )
    .expect("both keys are present");
    let signed = keys.sign(&params(&[("keyword", "a b!'()*")]), 1);
    assert!(query_string(&signed).starts_with("keyword=a%20b&wts=1&w_rid="));
}

#[test]
fn correspond_path_is_one_rsa_block() {
    let path = correspond_path(1_684_466_082_562).expect("the public key parses");
    assert_eq!(path.len(), 256);
    assert!(path.bytes().all(|byte| byte.is_ascii_hexdigit()));
}
