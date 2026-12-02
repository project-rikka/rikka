use rikka_svg::{Error, MAX_PIXELS, Raster, Svg};

const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
    <rect width="10" height="10" fill="#ff0000"/>
</svg>"##;

const TRANSLUCENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4">
    <rect width="4" height="4" fill="#ff0000" fill-opacity="0.5"/>
</svg>"##;

fn pixel(raster: &Raster, x: u32, y: u32) -> [u8; 4] {
    let at = (y * raster.width() + x) as usize * 4;
    raster.pixels()[at..at + 4]
        .try_into()
        .expect("pixel has four bytes")
}

#[test]
fn returns_straight_alpha_pixels() {
    let raster = Svg::from_bytes(TRANSLUCENT.as_bytes())
        .expect("valid document")
        .render(8, 8)
        .expect("raster rendered");

    let [red, green, blue, alpha] = pixel(&raster, 4, 4);
    assert_eq!(
        (red, green, blue),
        (255, 0, 0),
        "red stays red at half alpha"
    );
    assert!(
        (126..=130).contains(&alpha),
        "half transparent, got {alpha}"
    );
}

#[test]
fn rejects_malformed_documents() {
    assert!(matches!(
        Svg::from_bytes(b"not markup at all"),
        Err(Error::Malformed(_))
    ));
    assert!(matches!(
        Svg::from_bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"0\" height=\"0\"/>"),
        Err(Error::NoSize)
    ));
}

#[test]
fn rejects_unrenderable_sizes_before_allocating() {
    let svg = Svg::from_bytes(SQUARE.as_bytes()).expect("valid document");

    assert!(matches!(
        svg.render(0, 32),
        Err(Error::InvalidSize {
            width: 0,
            height: 32
        })
    ));

    let side = (MAX_PIXELS as f64).sqrt() as u32 + 1;
    assert!(matches!(
        svg.render(side, side),
        Err(Error::TooManyPixels { .. })
    ));
}

#[test]
fn documents_report_whether_they_follow_the_color_scheme() {
    const NESTED: &str = "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI0IiBoZWlnaHQ9IjQiPjxzdHlsZT5AbWVkaWEgKHByZWZlcnMtY29sb3Itc2NoZW1lOiBkYXJrKSB7IHJlY3QgeyBmaWxsOiAjMDAwMGZmIH0gfTwvc3R5bGU+PHJlY3Qgd2lkdGg9IjQiIGhlaWdodD0iNCIgZmlsbD0iI2ZmMDAwMCIvPjwvc3ZnPg==";
    let cases = [
        (
            "@media (prefers-color-scheme: dark) { rect { fill: #0000ff } }",
            "",
            true,
        ),
        (
            "@media not (prefers-color-scheme: light) { rect { fill: #0000ff } }",
            "",
            true,
        ),
        (
            "@media (max-width: 32px) { rect { fill: #0000ff } }",
            "",
            false,
        ),
        ("rect { fill: #0000ff }", "", false),
        (
            "",
            &format!(r#"<image width="4" height="4" href="data:image/svg+xml;base64,{NESTED}"/>"#),
            true,
        ),
    ];
    for (style, body, expected) in cases {
        let document = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4">
                <style>{style}</style><rect width="4" height="4"/>{body}
            </svg>"##
        );
        let svg = Svg::from_bytes(document.as_bytes()).expect("valid document");
        assert_eq!(svg.follows_color_scheme(), expected, "{style}{body}");
    }
}
