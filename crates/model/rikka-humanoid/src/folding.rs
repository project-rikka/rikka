use rikka_text_unicode::nfkc;

/// A name of a bone or morph without what people write differently: the case of latin letters and
/// the width of letters and kana.
#[must_use]
pub fn folded_name(name: &str) -> String {
    let mut folded = nfkc(name.trim()).into_owned();
    folded.make_ascii_lowercase();
    folded
}
