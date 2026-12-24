use rikka_proton_contentline::{
    ContentLine, Parameter, decode_charset, decode_q_encoded, decode_quoted_printable, escape_text,
    read_lines, split_unescaped, unescape_text,
};
use rikka_test_property::{Property, Source};

const CARD: &str = "BEGIN:VCARD\r\nitem1.TEL;TYPE=work,voice;PREF=1:+1\r\n\
    ATTENDEE;CN=\"Doe, John\";X=^n^'^^:mailto:j@x\r\nNOTE:a\\, b\\n\r\n  folded\r\nEND:VCARD\r\n";

#[test]
fn any_text_reads_without_a_panic() {
    Property::new().cases(2048).check(
        |source| match source.bool() {
            true => source.damage(CARD.as_bytes()).0,
            false => source.string(0..=60).into_bytes(),
        },
        |bytes| {
            let text = String::from_utf8_lossy(&bytes);
            let _ = split_unescaped(&text, ';');
            let _ = unescape_text(&text);
            let _ = decode_quoted_printable(&bytes);
            let _ = decode_q_encoded(&bytes);
            let _ = decode_charset(&bytes, Some(&text));
            for line in read_lines(&text).unwrap_or_default() {
                let written = line.to_string();
                let read = read_lines(&written).unwrap();
                assert_eq!(read.len(), 1, "{written:?}");
                assert_eq!(read[0].value(), line.value(), "{written:?}");
                assert_eq!(read[0].to_string(), written);
            }
        },
    );
}

fn words(source: &mut Source) -> String {
    source.string(0..=40).replace('\r', "")
}

#[test]
fn written_lines_come_back() {
    Property::new().cases(1024).check(
        |source| (words(source), source.vec(1..=3, words)),
        |(value, parameters)| {
            let line = ContentLine::new("NOTE", escape_text(&value))
                .with_parameter(Parameter::with_values("CN", parameters));
            let read = read_lines(&line.to_string()).unwrap();
            assert_eq!(read, [line]);
            assert_eq!(unescape_text(read[0].value()), value);
        },
    );
}
