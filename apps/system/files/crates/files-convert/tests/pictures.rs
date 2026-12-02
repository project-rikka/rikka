use files_convert::{PictureFormat, Scale, Target};
use rikka_image::{ColorType, Image, read};
use rikka_types::Color;

use crate::support::{names, succeeded};

fn picture(width: u32, height: u32) -> Image {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[(x * 7) as u8, (y * 5) as u8, 90, 255]);
        }
    }
    Image::from_rgba8(width, height, pixels).expect("build picture")
}

#[test]
fn picture_formats_convert_and_decode() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("photo.png");
    picture(40, 30).save(&source).expect("write source");

    for format in PictureFormat::ALL {
        if format == PictureFormat::Png {
            continue;
        }
        succeeded(&[&source], Target::Picture(format), "");
        let written = folder.path().join(format!("photo.{}", format.extension()));
        let bytes = std::fs::read(&written).unwrap_or_else(|_| panic!("{format:?} output missing"));
        let decoded = read(bytes)
            .decode()
            .unwrap_or_else(|error| panic!("{format:?}: {error}"));
        assert_eq!(decoded.dimensions(), (40, 30), "{format:?}");
    }
}

#[test]
fn conversion_never_overwrites() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("photo.png");
    picture(8, 8).save(&source).expect("write source");
    std::fs::write(folder.path().join("photo.jpg"), b"keep me").expect("write bystander file");

    succeeded(&[&source], Target::Picture(PictureFormat::Jpeg), "");
    succeeded(&[&source], Target::Shrink(Scale::Half), " (small)");
    succeeded(&[&source], Target::Shrink(Scale::Half), " (small)");

    assert_eq!(
        std::fs::read(folder.path().join("photo.jpg")).expect("read bystander file"),
        b"keep me"
    );
    assert_eq!(
        names(folder.path()),
        [
            "photo (2).jpg",
            "photo (small) (2).png",
            "photo (small).png",
            "photo.jpg",
            "photo.png"
        ]
    );
    let small = read(folder.path().join("photo (small).png"))
        .decode()
        .expect("decode shrunk picture");
    assert_eq!(small.dimensions(), (4, 4));
}

#[test]
fn jpeg_flattens_alpha_onto_white() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("clear.png");
    Image::filled(4, 4, ColorType::Rgba8, Color::rgba(0.0, 0.0, 0.0, 0.0))
        .expect("build transparent picture")
        .save(&source)
        .expect("write source");

    succeeded(&[&source], Target::Picture(PictureFormat::Jpeg), "");

    let flattened = read(folder.path().join("clear.jpg"))
        .decode()
        .expect("decode jpeg");
    let corner = flattened.pixel(0, 0).expect("pixel in bounds");
    assert!(
        corner.r > 0.95 && corner.g > 0.95 && corner.b > 0.95,
        "{corner:?}"
    );
}
