use rikka_physics_geometry::*;

#[test]
fn build_validates_grid() {
    assert_eq!(
        HeightField::build(&HeightFieldDef::new(&[0.0; 3], 3, 1)),
        Err(Error::HeightFieldTooSmall {
            rows: 1,
            columns: 3
        })
    );
    assert_eq!(
        HeightField::build(&HeightFieldDef::new(&[0.0; 5], 3, 2)),
        Err(Error::HeightFieldSize {
            expected: 6,
            actual: 5
        })
    );
}
