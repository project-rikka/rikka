use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use rikka_clipboard::{Lazy, PNG, TEXT_TYPES};
use rikka_remote_clipboard::Peer;
use rikka_remote_wire::{
    CLIPBOARD_PNG, CLIPBOARD_TEXT, ClipboardContent, ClipboardEntry, ClipboardMessage,
    LONGEST_INLINE_CLIPBOARD,
};

const WAIT: Duration = Duration::from_secs(10);

struct Harness {
    peer: Arc<Peer>,
    requests: mpsc::Receiver<ClipboardMessage>,
}

impl Harness {
    fn new() -> Harness {
        let (sent, requests) = mpsc::channel();
        let peer = Peer::new(move |message| {
            sent.send(message).unwrap();
        });
        Harness { peer, requests }
    }

    fn next_request(&self) -> (u32, u32, String) {
        match self.requests.recv_timeout(WAIT).unwrap() {
            ClipboardMessage::Request {
                serial,
                request,
                mime,
            } => (serial, request, mime),
            other => panic!("expected a request, got {other:?}"),
        }
    }

    fn asked_nothing(&self) -> bool {
        self.requests.try_recv().is_err()
    }
}

fn text(text: &str) -> ClipboardEntry {
    ClipboardEntry {
        mime: CLIPBOARD_TEXT.to_owned(),
        content: ClipboardContent::Inline(text.as_bytes().to_vec()),
    }
}

fn picture() -> ClipboardEntry {
    ClipboardEntry {
        mime: CLIPBOARD_PNG.to_owned(),
        content: ClipboardContent::Deferred,
    }
}

fn rendered(lazy: &Lazy, mime: &str) -> Option<Vec<u8>> {
    lazy.render(mime).map(|data| data.to_vec())
}

fn render_later(lazy: &Lazy, mime: &'static str) -> thread::JoinHandle<Option<Vec<u8>>> {
    let lazy = lazy.clone();
    thread::spawn(move || rendered(&lazy, mime))
}

#[test]
fn inline_text_renders_under_every_text_type_without_asking() {
    let harness = Harness::new();
    let lazy = harness.peer.adopt(1, vec![text("こんにちは")]).unwrap();
    assert_eq!(lazy.mime_types(), TEXT_TYPES);
    for mime in TEXT_TYPES {
        assert_eq!(
            rendered(&lazy, mime),
            Some("こんにちは".as_bytes().to_vec())
        );
    }
    assert!(harness.asked_nothing());
}

#[test]
fn deferred_data_is_requested_once_then_kept() {
    let harness = Harness::new();
    let lazy = harness.peer.adopt(7, vec![text("a"), picture()]).unwrap();
    assert!(lazy.offers(PNG));
    let first = render_later(&lazy, PNG);
    let second = render_later(&lazy, PNG);
    let (serial, request, mime) = harness.next_request();
    assert_eq!((serial, mime.as_str()), (7, CLIPBOARD_PNG));
    harness.peer.delivered(request, vec![1, 2, 3]);
    assert_eq!(first.join().unwrap(), Some(vec![1, 2, 3]));
    assert_eq!(second.join().unwrap(), Some(vec![1, 2, 3]));
    assert_eq!(rendered(&lazy, PNG), Some(vec![1, 2, 3]));
    assert!(harness.asked_nothing());
}

#[test]
fn unavailable_or_superseded_data_renders_nothing() {
    let harness = Harness::new();
    let lazy = harness.peer.adopt(1, vec![picture()]).unwrap();
    let waiting = render_later(&lazy, PNG);
    let (_, request, _) = harness.next_request();
    harness.peer.unavailable(request);
    assert_eq!(waiting.join().unwrap(), None);

    let waiting = render_later(&lazy, PNG);
    harness.next_request();
    harness.peer.adopt(2, vec![picture()]).unwrap();
    assert_eq!(waiting.join().unwrap(), None);
    assert_eq!(rendered(&lazy, PNG), None);
    assert!(harness.asked_nothing());
}

#[test]
fn closing_fails_waiting_renders_but_keeps_what_arrived() {
    let harness = Harness::new();
    let lazy = harness
        .peer
        .adopt(1, vec![text("kept"), picture()])
        .unwrap();
    let waiting = render_later(&lazy, PNG);
    harness.next_request();
    harness.peer.close();
    assert_eq!(waiting.join().unwrap(), None);
    assert_eq!(rendered(&lazy, TEXT_TYPES[0]), Some(b"kept".to_vec()));
    assert_eq!(rendered(&lazy, PNG), None);
    assert!(harness.asked_nothing());
}

#[test]
fn settling_fetches_the_missing_data_into_a_standalone_offer() {
    let harness = Harness::new();
    harness
        .peer
        .adopt(3, vec![text("caption"), picture()])
        .unwrap();
    let peer = Arc::clone(&harness.peer);
    let settling = thread::spawn(move || peer.settle(WAIT));
    let (serial, request, _) = harness.next_request();
    assert_eq!(serial, 3);
    harness.peer.delivered(request, vec![9; 4]);
    let offer = settling.join().unwrap().unwrap();
    assert_eq!(offer.data(PNG).as_deref(), Some(&[9_u8; 4][..]));
    for mime in TEXT_TYPES {
        assert_eq!(offer.data(mime).as_deref(), Some(&b"caption"[..]));
    }
}

#[test]
fn settling_leaves_alone_what_needs_nothing_or_left_the_clipboard() {
    let harness = Harness::new();
    harness.peer.adopt(1, vec![text("only text")]).unwrap();
    assert!(harness.peer.settle(WAIT).is_none());

    harness.peer.adopt(2, vec![picture()]).unwrap();
    harness.peer.left_clipboard();
    assert!(harness.peer.settle(WAIT).is_none());
}

#[test]
fn an_unanswered_fetch_asks_again_next_time() {
    let harness = Harness::new();
    harness.peer.adopt(3, vec![picture()]).unwrap();
    assert!(harness.peer.settle(Duration::ZERO).is_none());
    let (_, first, _) = harness.next_request();
    assert!(harness.peer.settle(Duration::ZERO).is_none());
    let (_, second, _) = harness.next_request();
    assert_ne!(first, second);
}

#[test]
fn malformed_entries_are_refused() {
    let harness = Harness::new();
    let refused = [
        ClipboardEntry {
            mime: CLIPBOARD_TEXT.to_owned(),
            content: ClipboardContent::Deferred,
        },
        ClipboardEntry {
            mime: CLIPBOARD_TEXT.to_owned(),
            content: ClipboardContent::Inline(vec![0xFF, 0xFE]),
        },
        ClipboardEntry {
            mime: CLIPBOARD_PNG.to_owned(),
            content: ClipboardContent::Inline(vec![0; LONGEST_INLINE_CLIPBOARD + 1]),
        },
        ClipboardEntry {
            mime: "png".to_owned(),
            content: ClipboardContent::Deferred,
        },
    ];
    let kept = harness.peer.adopt(1, vec![text("kept")]).unwrap();
    for entry in refused {
        assert!(
            harness.peer.adopt(2, vec![entry.clone()]).is_none(),
            "{entry:?}"
        );
    }
    assert_eq!(rendered(&kept, TEXT_TYPES[0]), Some(b"kept".to_vec()));
    assert!(harness.asked_nothing());
}
