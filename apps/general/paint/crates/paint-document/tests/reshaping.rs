use rikka_image_edit::{Intent, Profile};

use crate::support::*;

#[test]
fn psd_conversion_embeds_profile() {
    let mut document = opened_psd("convert.psd");
    let p3 = Profile::display_p3();

    edit(
        &mut document,
        Edit::Convert {
            profile: p3.clone(),
            intent: Intent::Perceptual,
        },
    );

    assert_eq!(document.profile(), Some(&p3));
    let path = folder("convert-psd").join("converted.psd");
    document
        .save(&path, &paint_document::Saving::default())
        .expect("a save");
    let saved =
        rikka_psd::Document::read(&std::fs::read(&path).expect("bytes")).expect("a document");
    assert_eq!(saved.resources.icc_profile(), Some(&p3.icc()[..]));
    assert_ne!(saved.composite_rgba8().expect("pixels")[..4], RED);
}
