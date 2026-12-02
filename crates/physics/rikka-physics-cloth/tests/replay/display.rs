use std::f32::consts::FRAC_PI_2;

use crate::support::Sheet;
use glam::Mat4;
use rikka_physics_cloth::Cloth;
use rikka_physics_tailor::PieceKind;

fn drape_bytes(cloth: &Cloth, figure: rikka_physics_cloth::FigureId) -> Vec<u8> {
    let drape = cloth.drapes(figure).expect("drapes").remove(0);
    drape.ready.wait().expect("a drape");
    crate::support::read(&drape.buffer, drape.buffer.size())
}

#[test]
fn shown_capture_matches_captured_step() {
    let sheet = Sheet::new(8, 9, 0.025, PieceKind::Sheet);
    let mut simulating = crate::support::cloth(Cloth::builder());
    let mut showing = crate::support::cloth(Cloth::builder());
    let figure = simulating
        .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
        .expect("a figure");
    let shown = showing
        .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
        .expect("a figure");
    assert_eq!(figure, shown);
    let mut instance = sheet.instance();
    let mut captures = Vec::new();
    for frame in 0..30 {
        instance.set_transform(Mat4::from_rotation_x(-FRAC_PI_2 * (frame as f32 / 30.0)));
        crate::support::step(&mut simulating, figure, &instance, frame);
        if frame % 10 == 9 {
            let capture = simulating
                .capture()
                .expect("a capture")
                .finish()
                .expect("a finished capture");
            assert!(capture.bytes() > 0);
            captures.push((capture, drape_bytes(&simulating, figure)));
        }
    }
    for (capture, expected) in &captures {
        showing.show(capture).expect("a shown capture");
        assert_eq!(&drape_bytes(&showing, shown), expected);
    }
}
