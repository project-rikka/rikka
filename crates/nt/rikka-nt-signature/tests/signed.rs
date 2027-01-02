use rikka_nt_signature::{Digests, Error, Signer, SigningLevel, check_carried, check_listed};

use crate::support::{Authority, NAME, Purpose, program};

fn signer() -> Signer {
    Signer {
        name: NAME.to_owned(),
        level: SigningLevel::Authenticode,
    }
}

#[test]
fn signatures_hold_only_for_what_was_signed() {
    let authority = Authority::new();
    let roots = authority.roots();
    let plain = program(b"a driver");

    let digests = Digests::of(&plain).expect("an image");
    assert_eq!(check_carried(&digests, &roots), Err(Error::NotSigned));

    let signed = authority.sign(&plain, Purpose::Hardware);
    let digests = Digests::of(&signed).expect("an image");
    assert_eq!(check_carried(&digests, &roots), Ok(signer()));

    let mut changed = signed.clone();
    let place = changed
        .windows(8)
        .position(|part| part == b"a driver")
        .expect("its contents");
    changed[place] ^= 1;
    let digests = Digests::of(&changed).expect("an image");
    assert_eq!(check_carried(&digests, &roots), Err(Error::Changed));

    let other = authority.sign(&plain, Purpose::Mail);
    let digests = Digests::of(&other).expect("an image");
    assert_eq!(check_carried(&digests, &roots), Err(Error::WrongPurpose));

    let mut forged = signed;
    let last = forged.len() - 9;
    forged[last] ^= 1;
    let digests = Digests::of(&forged).expect("an image");
    assert_eq!(check_carried(&digests, &roots), Err(Error::WrongSignature));
}

#[test]
fn catalogs_vouch_for_what_they_list() {
    let authority = Authority::new();
    let roots = authority.roots();
    let (listed, other) = (program(b"listed"), program(b"another"));
    let catalog = authority.list(&listed);
    let digests = Digests::of(&listed).expect("an image");
    assert_eq!(check_listed(&digests, &catalog, &roots), Ok(signer()));
    let digests = Digests::of(&other).expect("an image");
    let checked = check_listed(&digests, &catalog, &roots);
    assert_eq!(checked, Err(Error::NotSigned));
}

#[test]
fn damaged_files_are_refused() {
    let authority = Authority::new();
    let roots = authority.roots();
    let signed = authority.sign(&program(b"a driver"), Purpose::Hardware);
    for len in (0..signed.len()).step_by(7) {
        if let Ok(digests) = Digests::of(&signed[..len]) {
            assert!(check_carried(&digests, &roots).is_err(), "cut at {len}");
        }
    }
}
