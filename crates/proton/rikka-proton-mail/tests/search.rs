use jiff::Timestamp;
use rikka_proton_mail::{Error, LabelId, MessageMetadata, SearchIndex, SearchQuery};
use rikka_proton_pgp::SymmetricKey;
use serde_json::{Value, json};

fn metadata(wire: Value) -> MessageMetadata {
    serde_json::from_value(wire).unwrap()
}

fn sample_index() -> SearchIndex {
    let mut index = SearchIndex::new();
    index.insert(
        metadata(json!({
            "ID": "m1", "AddressID": "a1", "Subject": "Résumé for the café job",
            "Sender": {"Address": "Zoe@Example.test", "Name": "Zoë Martin"},
            "ToList": [{"Address": "me@proton.test", "Name": "Me"}],
            "LabelIDs": ["0", "5"], "Time": 300, "NumAttachments": 1, "Unread": 1, "Flags": 1
        })),
        Some("Please find my résumé attached. I'm \u{2019}available\u{2019} on Monday."),
    );
    index.insert(
        metadata(json!({
            "ID": "m2", "AddressID": "a1", "Subject": "Invoice 42",
            "Sender": {"Address": "billing@shop.test", "Name": "Shop"},
            "ToList": [{"Address": "me@proton.test", "Name": "Me"}],
            "CCList": [{"Address": "accounting@proton.test", "Name": "Accounting"}],
            "LabelIDs": ["6", "5"], "Time": 200, "Flags": 1
        })),
        Some("Your invoice for the cafe order is due"),
    );
    index.insert(
        metadata(json!({
            "ID": "m3", "AddressID": "a2", "Subject": "Expired offer",
            "Sender": {"Address": "deals@shop.test", "Name": "Deals"},
            "LabelIDs": ["0", "5"], "Time": 100, "ExpirationTime": 1, "Flags": 1
        })),
        Some("cafe discount"),
    );
    index
}

fn search_ids(index: &SearchIndex, query: &SearchQuery) -> Vec<String> {
    index
        .search(query)
        .iter()
        .map(|metadata| metadata.id().to_string())
        .collect()
}

#[test]
fn queries_follow_proton_semantics() {
    let index = sample_index();
    let inbox = LabelId::from("0");

    let cases: Vec<(SearchQuery, Vec<&str>)> = vec![
        (SearchQuery::new().keywords("cafe"), vec!["m1", "m2"]),
        (SearchQuery::new().keywords("CAFÉ résumé"), vec!["m1"]),
        (
            SearchQuery::new().keywords("\"invoice for the\""),
            vec!["m2"],
        ),
        (
            SearchQuery::new().keywords("\u{201c}the cafe order\u{201d}"),
            vec!["m2"],
        ),
        (
            SearchQuery::new().keywords("\u{201c}for the cafe"),
            vec!["m1", "m2"],
        ),
        (SearchQuery::new().keywords("i'm 'available'"), vec!["m1"]),
        (SearchQuery::new().keywords("accounting"), vec!["m2"]),
        (SearchQuery::new().from("zoe@example"), vec!["m1"]),
        (SearchQuery::new().from("zoe martin"), vec!["m1"]),
        (SearchQuery::new().to("accounting@"), vec!["m2"]),
        (SearchQuery::new().subject("invoice"), vec!["m2"]),
        (
            SearchQuery::new().keywords("cafe").label(&inbox),
            vec!["m1"],
        ),
        (
            SearchQuery::new().begin(Timestamp::from_second(250).unwrap()),
            vec!["m1"],
        ),
        (
            SearchQuery::new().end(Timestamp::from_second(250).unwrap()),
            vec!["m2"],
        ),
        (SearchQuery::new().with_attachments(true), vec!["m1"]),
        (SearchQuery::new().unread(false), vec!["m2"]),
        (SearchQuery::new().oldest_first(), vec!["m2", "m1"]),
        (SearchQuery::new().limit(1), vec!["m1"]),
        (SearchQuery::new().keywords("nowhere"), vec![]),
    ];

    for (query, expected) in cases {
        assert_eq!(search_ids(&index, &query), expected, "{query:?}");
    }
}

#[test]
fn sealed_index_requires_key() {
    let index = sample_index();
    let key = SymmetricKey::generate();
    let blob = index.seal(&key).unwrap();

    let reopened = SearchIndex::open(&blob, &key).unwrap();
    assert_eq!(reopened.len(), 3);
    assert_eq!(
        search_ids(&reopened, &SearchQuery::new().keywords("discount")),
        Vec::<String>::new()
    );
    assert_eq!(
        search_ids(&reopened, &SearchQuery::new().keywords("résumé")),
        vec!["m1"]
    );

    let failures = [
        SearchIndex::open(&blob, &SymmetricKey::generate()),
        SearchIndex::open(&blob[..blob.len() - 1], &key),
        SearchIndex::open(b"not an index", &key),
    ];
    for failure in failures {
        assert!(
            matches!(failure, Err(Error::IndexDecryption)),
            "{failure:?}"
        );
    }
}
