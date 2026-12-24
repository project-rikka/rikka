use rikka_barcode::{Picture, QrCode, read, read_framed};
use rikka_test_property::{Property, check};

use crate::support::{Canvas, PAPER};

const MODULE: u32 = 4;
const MARGIN: u32 = 24;

fn assert_reads_back(text: &str) {
    let side = QrCode::encode(text).expect("text fits").side() as u32 * MODULE;
    let mut canvas = Canvas::filled(side + 2 * MARGIN, side + 2 * MARGIN, PAPER);
    canvas.code(text, (MARGIN, MARGIN), MODULE, false);
    let picture = Picture::rgba(canvas.width, canvas.height, &canvas.pixels).unwrap();
    let found = read(&picture).expect("the picture reads");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text(), text);
}

#[test]
fn any_ascii_reads_back_from_its_code() {
    check(
        |source| {
            source.vec(1..=80, |source| {
                char::from(source.int(1..=u8::try_from(i8::MAX).unwrap()))
            })
        },
        |letters| assert_reads_back(&letters.into_iter().collect::<String>()),
    );
}

#[test]
fn lines_of_a_contact_stay_lines() {
    assert_reads_back(
        "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:山田 太郎\r\nTEL:+81-90-0000-0000\r\nEND:VCARD\r\n",
    );
}

#[test]
fn any_pixels_read_without_panicking() {
    Property::new().cases(256).check(
        |source| {
            let (width, height) = (source.int(1..=24_u32), source.int(1..=24_u32));
            let bytes = (width * height * 4) as usize;
            (width, height, source.bytes(bytes..=bytes))
        },
        |(width, height, pixels)| {
            let picture = Picture::rgba(width, height, &pixels).expect("a whole picture");
            let _ = read(&picture);
            let _ = read_framed(&picture);
        },
    );
}
