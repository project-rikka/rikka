use rikka_nt_motion::Bonds;

const X: u32 = 1;
const Y: u32 = 2;
const SCALE: u32 = 4;

const SHEET: u32 = 10;
const COLUMNS: u32 = 11;
const ROWS: u32 = 12;
const PREVIEW: u32 = 13;

fn sheet() -> Bonds<u32> {
    let mut bonds = Bonds::default();
    bonds.bind(SHEET, COLUMNS, X);
    bonds.bind(SHEET, ROWS, Y | SCALE);
    bonds
}

#[test]
fn headers_follow_their_sheet_in_the_parts_they_share() {
    assert_eq!(sheet().led_by(SHEET), [(COLUMNS, X), (ROWS, Y | SCALE)]);
}

#[test]
fn a_bond_works_both_ways_and_passes_on_only_what_it_shares() {
    let mut bonds = sheet();
    bonds.bind(ROWS, PREVIEW, X | Y);
    assert_eq!(bonds.led_by(PREVIEW), [(ROWS, X | Y), (SHEET, Y)]);
}

#[test]
fn rings_end() {
    let mut bonds = sheet();
    bonds.bind(COLUMNS, ROWS, X | Y);
    assert_eq!(
        bonds.led_by(SHEET),
        [(COLUMNS, X | Y), (ROWS, X | Y | SCALE)]
    );
}

#[test]
fn a_later_bond_takes_the_place_of_an_earlier_one() {
    let mut bonds = sheet();
    bonds.bind(COLUMNS, SHEET, X | SCALE);
    bonds.bind(ROWS, SHEET, 0);
    assert_eq!(bonds.led_by(SHEET), [(COLUMNS, X | SCALE)]);
    assert!(!bonds.holds(ROWS));
}

#[test]
fn one_that_is_gone_leads_nobody() {
    let mut bonds = sheet();
    bonds.forget(SHEET);
    assert!(bonds.led_by(SHEET).is_empty());
    assert!(!bonds.holds(COLUMNS));
}
