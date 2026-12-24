use rikka_proton_contacts::{Property, VCard};
use rikka_test_property::{Source, check};

fn text(source: &mut Source) -> String {
    let text = match source.bool() {
        true => source.string(1..=40),
        false => source
            .pick(&[
                "a,b",
                "a;b",
                "\\n",
                "\\",
                ":",
                "\"",
                "line\nline",
                " x ",
                "END:VCARD",
            ])
            .to_owned(),
    };
    text.replace('\r', "")
}

#[test]
fn any_contact_reads_back_as_written() {
    check(
        |source| {
            (
                text(source),
                source.vec(1..=3, text),
                source.vec(2..=5, |source| source.vec(1..=2, text)),
                source
                    .pick(&["work", "home,cell", "a;b", "a:b", "x y"])
                    .to_owned(),
            )
        },
        |(name, categories, address, kind)| {
            let card = VCard::new()
                .with(Property::text("FN", &name))
                .with(Property::list("CATEGORIES", &categories))
                .with(Property::structured("ADR", &address).with_parameter("TYPE", kind));
            let written = card.to_string();
            let read = VCard::parse(&written).expect("a written card reads");
            assert_eq!(read, card, "{written}");
            let first = |property: &str| read.first(property).expect("the property is kept");
            assert_eq!(first("FN").text_value(), name);
            assert_eq!(first("CATEGORIES").list_value(), categories);
            assert_eq!(first("ADR").components(), address);
        },
    );
}
