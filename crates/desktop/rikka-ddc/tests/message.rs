use rikka_ddc::{Error, Reading, Vcp, get_request, read_reply, set_request};

fn reply(bytes: &[u8]) -> Vec<u8> {
    let checksum = bytes.iter().fold(0x50, |sum, byte| sum ^ byte);
    bytes.iter().copied().chain([checksum]).collect()
}

#[test]
fn requests_follow_ddc_ci_framing() {
    assert_eq!(get_request(Vcp::LUMINANCE), [0x51, 0x82, 0x01, 0x10, 0xAC]);
    assert_eq!(
        set_request(Vcp::LUMINANCE, 0x0032),
        [0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9A]
    );
}

#[test]
fn reply_reads_current_and_maximum() {
    let bytes = reply(&[0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32]);
    assert_eq!(
        read_reply(Vcp::LUMINANCE, &bytes).expect("well-formed reply"),
        Reading {
            current: 50,
            maximum: 100
        }
    );
}

#[test]
fn reply_failures_are_named() {
    let unsupported = reply(&[0x6E, 0x88, 0x02, 0x01, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00]);
    assert!(matches!(
        read_reply(Vcp::LUMINANCE, &unsupported),
        Err(Error::Unsupported(0x10))
    ));

    let mut corrupt = reply(&[0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32]);
    corrupt[9] ^= 1;
    assert!(matches!(
        read_reply(Vcp::LUMINANCE, &corrupt),
        Err(Error::Corrupt)
    ));

    let other = reply(&[0x6E, 0x88, 0x02, 0x00, 0x12, 0x00, 0x00, 0x64, 0x00, 0x32]);
    assert!(matches!(
        read_reply(Vcp::LUMINANCE, &other),
        Err(Error::Corrupt)
    ));

    let null = [0x6E, 0x80, 0xBE];
    assert!(matches!(
        read_reply(Vcp::LUMINANCE, &null),
        Err(Error::Busy)
    ));
}
