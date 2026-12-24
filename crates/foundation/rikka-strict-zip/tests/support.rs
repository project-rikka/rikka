use rikka_deflate::{Deflater, Level};
use rikka_strict_zip::{Archive, Limits, Packed, Result, Writer};

pub(crate) const MEDIA_TYPE: &str = "application/x-sample";
pub(crate) const ENTRIES: [(&str, &[u8]); 3] = [
    ("model.json", b"{}\n"),
    ("body/a.bin", &[7; 300]),
    ("body/empty.bin", b""),
];

pub(crate) fn sample() -> Vec<u8> {
    let mut deflater = Deflater::new(Level::Balanced);
    let mut writer = Writer::new(Vec::new(), MEDIA_TYPE).unwrap();
    for (index, (name, bytes)) in ENTRIES.into_iter().enumerate() {
        let packed = match index {
            0 => Packed::stored(bytes),
            _ => Packed::deflated(bytes, &mut deflater),
        };
        writer.add(name, &packed).unwrap();
    }
    writer.finish().unwrap()
}

pub(crate) fn contents(file: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let archive = Archive::open(file, MEDIA_TYPE, &Limits::FORMAT)?;
    archive
        .entries()
        .iter()
        .map(|entry| Ok((entry.name().to_owned(), archive.read(entry)?)))
        .collect()
}
