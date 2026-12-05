use rikka_encoding::{Encoding, WINDOWS_1252, guess};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Text<'a> {
    Wide(String),
    Ansi(&'a [u8]),
}

#[derive(Clone, Copy)]
pub(crate) struct Decoder {
    encoding: &'static Encoding,
}

impl Decoder {
    pub(crate) fn for_texts<'t, 'a: 't>(texts: impl IntoIterator<Item = &'t Text<'a>>) -> Decoder {
        let samples: Vec<&[u8]> = texts
            .into_iter()
            .filter_map(|text| match text {
                Text::Ansi(bytes) if !bytes.is_ascii() => Some(*bytes),
                _ => None,
            })
            .collect();
        let encoding = match samples.is_empty() {
            true => WINDOWS_1252,
            false => guess(samples, None),
        };
        Decoder { encoding }
    }

    pub(crate) fn decode(self, text: &Text<'_>) -> String {
        match text {
            Text::Wide(text) => text.clone(),
            Text::Ansi(bytes) => self
                .encoding
                .decode_without_bom_handling(bytes)
                .0
                .into_owned(),
        }
    }
}
