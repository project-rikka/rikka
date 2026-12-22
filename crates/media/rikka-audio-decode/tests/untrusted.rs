use std::net::TcpListener;

use crate::tones::{AAC_ITUNES, FRAMES};

const CLAIMED: &[u8] = b"0000000000005208";

#[test]
fn claimed_gapless_length_reserves_nothing_unbacked() {
    let at = AAC_ITUNES
        .windows(CLAIMED.len())
        .position(|window| window == CLAIMED)
        .expect("the fixture states its length");
    for claim in [b"7FFFFFFFFFFFFFFF", b"00000FFFFFFFFFFF"] {
        let mut file = AAC_ITUNES.to_vec();
        file[at..at + CLAIMED.len()].copy_from_slice(claim);
        let sound = rikka_audio_decode::read(file).decode().unwrap();
        assert!(sound.frames() >= FRAMES, "{}", sound.frames());
    }
}

#[test]
fn sound_that_names_other_places_is_refused_without_reaching_them() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let dash = format!(
        "<?xml version=\"1.0\"?>\n\
         <MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" \
         profiles=\"urn:mpeg:dash:profile:isoff-on-demand:2011\" type=\"static\" \
         mediaPresentationDuration=\"PT10S\"><Period><AdaptationSet mimeType=\"audio/mp4\">\
         <Representation id=\"1\" bandwidth=\"1000\" codecs=\"mp4a.40.2\">\
         <BaseURL>http://127.0.0.1:{port}/a.mp4</BaseURL>\
         <SegmentBase indexRange=\"0-1\"/></Representation></AdaptationSet></Period></MPD>"
    );
    let session = "v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\ns=x\r\nc=IN IP4 127.0.0.1\r\nt=0 0\r\n\
                   m=audio 40000 RTP/AVP 0\r\n";
    let playlist = "ffconcat version 1.0\nfile 'other.mp3'\n";
    for named in [dash.as_str(), session, playlist] {
        assert!(rikka_audio_decode::read(named.as_bytes()).probe().is_err());
    }

    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err(), "nothing was contacted");
}
