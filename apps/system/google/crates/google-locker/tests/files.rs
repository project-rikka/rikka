use google_locker::{CHUNK, Error, Keyfile, Metadata, Thumbnail};

use crate::support::{PASSPHRASE, bytes, key, opened, sealed};

const TAG: usize = 16;

type Case = (&'static str, Vec<u8>, fn(&Error) -> bool);

fn metadata(size: usize) -> Metadata {
    Metadata {
        size: size as u64,
        modified: Some(1_700_000_000_000),
        thumbnail: Some(Thumbnail {
            width: 4,
            height: 3,
            picture: bytes(900, 9),
        }),
    }
}

#[test]
fn files_of_every_size_round_trip_and_report_their_lengths() {
    for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK + 5] {
        let plain = bytes(size, 1);
        let metadata = metadata(size);
        let sealer = key().seal_file("file-1", &metadata);
        let expected = sealer.sealed_length();
        let header = sealer.header().len();
        let sealed = sealed(key(), "file-1", &metadata, &plain);

        assert_eq!(sealed.len() as u64, expected, "size {size}");
        assert_eq!(google_locker::header_length(&sealed).unwrap(), header);
        assert_eq!(
            google_locker::plain_length(header, expected),
            Some(size as u64)
        );
        let (read, opened) = opened(key(), "file-1", &sealed).expect("an intact file");
        assert_eq!(read, metadata, "size {size}");
        assert!(opened == plain, "size {size}");
    }
}

#[test]
fn sealed_files_hide_their_contents() {
    let plain = b"the quarterly numbers are confidential".repeat(100);
    let sealed = sealed(key(), "file-1", &metadata(plain.len()), &plain);

    assert!(
        !sealed
            .windows(16)
            .any(|window| plain.windows(16).any(|part| part == window))
    );
}

#[test]
fn altered_files_are_refused() {
    let plain = bytes(2 * CHUNK + 100, 2);
    let intact = sealed(key(), "file-1", &metadata(plain.len()), &plain);
    let header = google_locker::header_length(&intact).unwrap();
    let chunk = CHUNK + TAG;
    let flipped = |at: usize| {
        let mut altered = intact.clone();
        altered[at] ^= 1;
        altered
    };
    let swapped = {
        let mut altered = intact[..header].to_vec();
        altered.extend_from_slice(&intact[header + chunk..header + 2 * chunk]);
        altered.extend_from_slice(&intact[header..header + chunk]);
        altered.extend_from_slice(&intact[header + 2 * chunk..]);
        altered
    };
    let cases: Vec<Case> = vec![
        ("flipped payload", flipped(header + 10), |error| {
            matches!(error, Error::Tampered)
        }),
        ("flipped metadata", flipped(header - 20), |error| {
            matches!(error, Error::Tampered)
        }),
        ("flipped file key", flipped(60), |error| {
            matches!(error, Error::Tampered)
        }),
        ("swapped chunks", swapped, |error| {
            matches!(error, Error::Tampered)
        }),
        (
            "truncated at a chunk",
            intact[..header + 2 * chunk].to_vec(),
            |error| matches!(error, Error::Truncated),
        ),
        (
            "truncated inside a chunk",
            intact[..intact.len() - 3].to_vec(),
            |error| matches!(error, Error::Truncated),
        ),
        (
            "extended",
            [intact.clone(), vec![0; 40]].concat(),
            |error| matches!(error, Error::Overlong),
        ),
    ];

    for (case, altered, expected) in cases {
        let refused = opened(key(), "file-1", &altered).expect_err(case);
        assert!(expected(&refused), "{case}: {refused}");
    }
}

#[test]
fn files_open_only_as_the_item_and_folder_they_were_sealed_for() {
    let sealed = sealed(key(), "file-1", &metadata(10), &bytes(10, 3));
    let (_, other) = Keyfile::create(PASSPHRASE).unwrap();

    assert!(matches!(
        opened(key(), "file-2", &sealed),
        Err(Error::Tampered)
    ));
    assert!(matches!(
        opened(&other, "file-1", &sealed),
        Err(Error::Tampered)
    ));
}

#[test]
fn sealing_more_or_less_than_declared_fails() {
    let mut sealer = key().seal_file("file-1", &metadata(4));
    let mut out = Vec::new();

    assert!(matches!(sealer.seal(&[0; 5], &mut out), Err(Error::Length)));
    sealer.seal(&[0; 3], &mut out).unwrap();
    assert!(matches!(sealer.finish(&mut out), Err(Error::Length)));
}
