use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

use music_core::{Error, Result};
use music_stream::{Fetcher, Plan, Spool};

const LENGTH: usize = 40_000;
const LARGE: usize = 7;
const LARGE_LENGTH: usize = 3 * 1024 * 1024 + 4096;
const MIB: usize = 1024 * 1024;
const REFUSED: usize = 403;

fn body(index: usize) -> Vec<u8> {
    let length = match index {
        LARGE => LARGE_LENGTH,
        _ => LENGTH,
    };
    (0..length).map(|byte| (byte * 7 + index) as u8).collect()
}

#[derive(Default)]
struct Served {
    cuts: AtomicUsize,
    asked: Mutex<Vec<(usize, usize)>>,
}

async fn serve(listener: TcpListener, served: Arc<Served>) {
    loop {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let served = Arc::clone(&served);
        tokio::spawn(async move {
            let mut reader = BufReader::new(&mut socket);
            let mut first = String::new();
            reader.read_line(&mut first).await.unwrap();
            let mut range = None;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).await.unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(requested) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    let (from, to) = requested.trim().split_once('-').unwrap();
                    range = Some((from.parse::<usize>().unwrap(), to.parse::<usize>().ok()));
                }
            }
            let index: usize = first
                .split('/')
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            served
                .asked
                .lock()
                .unwrap()
                .push((index, range.map_or(0, |(from, _)| from)));
            let whole = body(index);
            let (status, rest) = match range {
                _ if index == REFUSED => {
                    served.cuts.fetch_add(1, Ordering::SeqCst);
                    ("403 Forbidden", &[][..])
                }
                Some((from, _)) if from >= whole.len() => ("416 Range Not Satisfiable", &[][..]),
                Some((from, to)) => {
                    let to = to.map_or(whole.len(), |to| (to + 1).min(whole.len()));
                    ("206 Partial Content", &whole[from..to])
                }
                None => ("200 OK", &whole[..]),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                rest.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            let cutting = index == 2 && served.cuts.fetch_add(1, Ordering::SeqCst) == 0;
            let sent = match cutting {
                true => &rest[..rest.len() / 3],
                false => rest,
            };
            let _ = socket.write_all(sent).await;
            let _ = socket.shutdown().await;
        });
    }
}

fn fetched(fetcher: Fetcher, plan: impl FnOnce(u16) -> Plan) -> (Result<()>, Vec<u8>, Arc<Served>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut spool = Spool::create(&folder.path().join("track")).unwrap();
    let mut stored = spool.stored().unwrap();
    let served = Arc::new(Served::default());
    let answer = runtime.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(serve(listener, Arc::clone(&served)));
        fetcher.fetch(plan(port), &mut spool).await
    });
    drop(spool);
    let mut received = Vec::new();
    let _ = stored.read_to_end(&mut received);
    (answer, received, served)
}

#[test]
fn sized_pieces_land_in_place_after_a_cut() {
    let (answer, received, served) = fetched(Fetcher::new("test").ahead(3).tries(3), |port| {
        (1..=3).fold(Plan::new().lead(b"head".to_vec()), |plan, index| {
            plan.piece(
                format!("http://127.0.0.1:{port}/{index}"),
                Some(LENGTH as u64),
            )
        })
    });

    answer.unwrap();
    assert_eq!(
        served.cuts.load(Ordering::SeqCst),
        2,
        "piece 2 was asked for again"
    );
    let expected: Vec<u8> = (1..=3).flat_map(body).collect();
    assert_eq!(received, [b"head".to_vec(), expected].concat());
}

#[test]
fn unsized_pieces_arrive_in_order() {
    let (answer, received, _) = fetched(Fetcher::new("test").ahead(3).tries(3), |port| {
        (1..=3).fold(Plan::new().lead(b"head".to_vec()), |plan, index| {
            plan.piece(format!("http://127.0.0.1:{port}/{index}"), None)
        })
    });

    answer.unwrap();
    let expected: Vec<u8> = (1..=3).flat_map(body).collect();
    assert_eq!(received, [b"head".to_vec(), expected].concat());
}

#[test]
fn whole_file_fetches_its_tail_right_after_its_head() {
    let (answer, received, served) = fetched(Fetcher::new("test"), |port| {
        Plan::file(
            format!("http://127.0.0.1:{port}/{LARGE}"),
            Some(LARGE_LENGTH as u64),
        )
    });

    answer.unwrap();
    assert_eq!(received, body(LARGE));
    let starts: Vec<usize> = served
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(_, from)| *from)
        .collect();
    assert_eq!(starts, [0, 3 * MIB, MIB, 2 * MIB]);
}

#[test]
fn refused_piece_fails_once_as_refused() {
    let (answer, _, served) = fetched(Fetcher::new("test").tries(3), |port| {
        Plan::file(
            format!("http://127.0.0.1:{port}/{REFUSED}"),
            Some(LENGTH as u64),
        )
    });

    assert!(matches!(answer, Err(Error::Refused(_))), "{answer:?}");
    assert_eq!(
        served.cuts.load(Ordering::SeqCst),
        1,
        "a refusal is not retried"
    );
}
