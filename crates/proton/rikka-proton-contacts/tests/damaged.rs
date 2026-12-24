use rikka_proton_contacts::{VCard, parse_vcf};
use rikka_test_property::Property;

use crate::vcard::RFC_6350_EXAMPLE;

#[test]
fn damaged_cards_never_panic() {
    Property::new().cases(2048).check(
        |source| source.damage(RFC_6350_EXAMPLE.as_bytes()).into_text(),
        |text| {
            let _ = VCard::parse(&text);
            let _ = parse_vcf(&text);
        },
    );
}
