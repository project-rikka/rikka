use rikka_test_certificate_transparency::chrome_log_list;
use rikka_test_property::Property;

use crate::support::epoch_certificate;

#[test]
fn damaged_certificates_never_panic() {
    let certificate = epoch_certificate();
    let list = chrome_log_list();
    Property::new().cases(1024).check(
        |source| source.damage(&certificate.leaf),
        |leaf| {
            let _ = list.embedded_scts(&leaf.0, &certificate.issuer_public_key_info);
        },
    );
}
