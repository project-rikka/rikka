mod decoder;
mod encoder;
mod guess;

pub use decoder::{Decoded, Decoder, decode};
pub use encoder::{Unencodable, encode};
pub use encoding_rs::{
    BIG5, EUC_JP, EUC_KR, Encoding, GB18030, ISO_2022_JP, ISO_8859_2, KOI8_R, SHIFT_JIS, UTF_8,
    UTF_16BE, UTF_16LE, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252,
};
pub use guess::guess;
