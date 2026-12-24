use rikka_proton_mail::{MimeMessage, Parameters};
use rikka_test_property::check;

const BYTE_ORDER_MARK: char = '\u{feff}';

fn read(disposition: &str) -> Parameters {
    MimeMessage::parse(format!("Content-Disposition: {disposition}\r\n\r\n"))
        .root()
        .disposition()
        .expect("a disposition")
        .parameters()
        .clone()
}

#[test]
fn any_file_name_stays_inside_its_header() {
    check(
        |source| match source.bool() {
            true => source.string(1..=24).replace(BYTE_ORDER_MARK, "x"),
            false => source
                .pick(&[
                    "a\r\nBcc: x",
                    "\"",
                    "\\",
                    "=?utf-8?q?a=0D=0A?=",
                    " a ",
                    "\n",
                ])
                .to_owned(),
        },
        |name| {
            let encoded: String = name.bytes().map(|byte| format!("%{byte:02X}")).collect();
            let received = read(&format!("attachment; filename*=utf-8''{encoded}"));
            assert_eq!(received.get("filename"), Some(name.as_str()));
            let written = received.to_string();
            assert!(!written.contains(['\r', '\n']), "{written:?}");
            assert_eq!(
                read(&format!("attachment{written}")),
                received,
                "{written:?}"
            );
        },
    );
}
