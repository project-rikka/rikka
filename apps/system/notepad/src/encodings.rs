use rikka_app::prelude::*;
use rikka_encoding::{
    BIG5, EUC_JP, EUC_KR, Encoding, GB18030, ISO_2022_JP, ISO_8859_2, KOI8_R, SHIFT_JIS, UTF_8,
    UTF_16BE, UTF_16LE, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252,
};
use rikka_text_file::Format;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Script {
    Unicode,
    Japanese,
    SimplifiedChinese,
    TraditionalChinese,
    Korean,
    Western,
    CentralEuropean,
    Cyrillic,
}

impl Script {
    fn name(self) -> Label {
        match self {
            Script::Unicode => tr!("notepad.encoding.script.unicode"),
            Script::Japanese => tr!("notepad.encoding.script.japanese"),
            Script::SimplifiedChinese => tr!("notepad.encoding.script.simplified-chinese"),
            Script::TraditionalChinese => tr!("notepad.encoding.script.traditional-chinese"),
            Script::Korean => tr!("notepad.encoding.script.korean"),
            Script::Western => tr!("notepad.encoding.script.western"),
            Script::CentralEuropean => tr!("notepad.encoding.script.central-european"),
            Script::Cyrillic => tr!("notepad.encoding.script.cyrillic"),
        }
    }
}

fn offered() -> [(Format, Script); 15] {
    [
        (Format::new(UTF_8, false), Script::Unicode),
        (Format::new(UTF_8, true), Script::Unicode),
        (Format::new(UTF_16LE, true), Script::Unicode),
        (Format::new(UTF_16BE, true), Script::Unicode),
        (Format::new(SHIFT_JIS, false), Script::Japanese),
        (Format::new(EUC_JP, false), Script::Japanese),
        (Format::new(ISO_2022_JP, false), Script::Japanese),
        (Format::new(GB18030, false), Script::SimplifiedChinese),
        (Format::new(BIG5, false), Script::TraditionalChinese),
        (Format::new(EUC_KR, false), Script::Korean),
        (Format::new(WINDOWS_1252, false), Script::Western),
        (Format::new(WINDOWS_1250, false), Script::CentralEuropean),
        (Format::new(ISO_8859_2, false), Script::CentralEuropean),
        (Format::new(WINDOWS_1251, false), Script::Cyrillic),
        (Format::new(KOI8_R, false), Script::Cyrillic),
    ]
}

pub(crate) fn formats() -> impl Iterator<Item = Format> {
    offered().into_iter().map(|(format, _)| format)
}

pub(crate) fn encodings() -> impl Iterator<Item = &'static Encoding> {
    formats()
        .filter(|format| !format.bom || format.encoding != UTF_8)
        .map(|format| format.encoding)
}

pub(crate) fn short_name(format: Format) -> Label {
    match format.encoding {
        encoding if encoding == UTF_8 && format.bom => tr!("notepad.encoding.utf-8-bom"),
        encoding if encoding == UTF_16LE => Label::from("UTF-16 LE"),
        encoding if encoding == UTF_16BE => Label::from("UTF-16 BE"),
        encoding => Label::from(encoding.name()),
    }
}

pub(crate) fn described(format: Format) -> Label {
    let script = offered()
        .into_iter()
        .find(|(offered, _)| offered.encoding == format.encoding)
        .map(|(_, script)| script);
    match script {
        Some(script) => tr!(
            "notepad.encoding.described",
            script = script.name().as_str(),
            name = short_name(format).as_str()
        ),
        None => short_name(format),
    }
}
