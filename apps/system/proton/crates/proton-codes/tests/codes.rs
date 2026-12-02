use proton_codes::{CodeStore, code_at};

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_700_000_000).expect("a moment")
}

#[test]
fn imports_google_authenticator_export() {
    let mut codes = CodeStore::new();
    let uri = "otpauth-migration://offline?data=CjUKBWYkQUSTEgdNWUxBQkVMGghNWUlTU1VFUiACKAIwAkITNjE5NGJjMTczNzcyNzc5ODc5MxACGAEgAA%3D%3D";

    let added = codes.import(uri, None, now()).expect("the export is read");

    assert_eq!(added, 1);
    assert_eq!(codes.all().len(), 1);
}

#[test]
fn totp_matches_rfc_6238() {
    let at = jiff::Timestamp::from_second(59).expect("a moment");
    let uri = "otpauth://totp/person?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8";

    let code = code_at(uri, at).expect("the code is worked out");

    assert_eq!(code.now, "94287082");
    assert_eq!(code.remaining, 1);
    assert_eq!(code.period, 30);
}
