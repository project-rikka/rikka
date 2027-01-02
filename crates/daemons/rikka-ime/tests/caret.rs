use rikka_ime::{Caret, Typing};
use rikka_types::Rect;

#[test]
fn only_what_an_x11_client_reports_is_counted_in_its_pixels() {
    let caret = Caret {
        x: 800,
        y: 600,
        width: 2,
        height: 20,
    };
    let spot = Some(Rect::new(1200.0, 900.0, 3.0, 30.0));
    let logical = Some(Rect::new(800.0, 600.0, 2.0, 20.0));
    for caret in [Some(caret), None] {
        let typing = Typing {
            caret,
            x11_units: 1.5,
        };
        assert_eq!(typing.rect(spot), logical);
    }
    assert_eq!(Typing::default().rect(spot), spot);
    assert_eq!(Typing::default().rect(None), None);
}
