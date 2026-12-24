use rikka_psd::Document;
use rikka_psd_render::render_rgba;
use rikka_test_property::Property;

use crate::seeded::Seeded;

const LARGEST_CANVAS: u64 = 1 << 16;

#[test]
fn damaged_documents_render_without_panic() {
    let originals: Vec<Vec<u8>> = (0..8)
        .map(|seed| Seeded::new(seed, 40, 30).document().to_bytes().unwrap())
        .collect();
    Property::new().cases(256).check(
        |source| {
            let original = source.below(originals.len());
            source.damage(&originals[original])
        },
        |damaged| {
            if let Ok(document) = Document::read(&damaged.0)
                && u64::from(document.width) * u64::from(document.height) <= LARGEST_CANVAS
            {
                let _ = render_rgba(&document);
            }
        },
    );
}
