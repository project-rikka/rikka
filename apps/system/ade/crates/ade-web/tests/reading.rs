use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use ade_web::{Content, Error, Page, Room, Shown, Web};
use rikka_net::Client;
use tempfile::TempDir;

use crate::support::{Answer, Site};

const ROOM: Room = Room {
    whole: 1_000,
    start: 300,
    headings: 4,
};

const EXTRACTOR: &str = "#!/bin/sh
case \"$(cat \"$5\")\" in
  *scan*) printf '\\f\\f' ;;
  *endless*) yes 'The same line over and over.' ;;
  *broken*) echo 'Syntax Error: no trailer' >&2; exit 1 ;;
  *) printf 'First page of the paper.\\n\\fSecond page of the paper.\\n\\f' ;;
esac
";

fn web() -> Web {
    Web::builder().client(Client::builder()).build()
}

fn folder() -> TempDir {
    tempfile::tempdir().expect("temp dir should be created")
}

fn read_back(path: &Path) -> String {
    std::fs::read_to_string(path).expect("saved file should be readable")
}

fn text(page: &Page) -> (&Path, &Shown) {
    match &page.content {
        Content::Text { path, shown, .. } => (path, shown),
        other => panic!("{other:?} is not text"),
    }
}

#[tokio::test]
async fn short_page_is_shown_whole_and_kept_beside_its_original() {
    let html = format!(
        "<title>Short</title><nav>Menu</nav><main><h1>Short</h1><p>{}</p></main>",
        "Words of the page. ".repeat(20)
    );
    let served = html.clone();
    let site = Site::open(move |asked, _| match asked.path.as_str() {
        "/old" => Answer::new(301, "").header("location", "/new"),
        _ => Answer::html(served.clone()),
    })
    .await;
    let (web, folder) = (web(), folder());

    let page = web
        .read(&site.at("/old#part"), folder.path(), ROOM)
        .await
        .expect("page should be read");
    assert_eq!(page.address, site.at("/new"));
    assert_eq!(page.redirected_from, Some(site.at("/old")));
    assert_eq!(page.title.as_deref(), Some("Short"));
    assert_eq!(read_back(&page.original), html);
    let (path, shown) = text(&page);
    let expected = format!("# Short\n\n{}", "Words of the page. ".repeat(20).trim());
    assert_eq!(*shown, Shown::Whole(expected.clone()));
    assert_eq!(read_back(path), expected);

    let requests = site.asked().len();
    web.read(&site.at("/old"), folder.path(), ROOM)
        .await
        .expect("page should be read again");
    assert_eq!(site.asked().len(), requests);

    std::fs::remove_file(path).expect("saved page should be removable");
    let page = web
        .read(&site.at("/old"), folder.path(), ROOM)
        .await
        .expect("page should be fetched afresh");
    assert_eq!(read_back(text(&page).0), expected);
}

#[tokio::test]
async fn long_page_shows_its_start_and_outline() {
    let paragraph = "A line of text that takes some room.\n".repeat(8);
    let markdown = format!(
        "# Guide\n\n{paragraph}\n## Install\n\n```sh\n# not a heading\n```\n\n### Linux\n\n\
         {paragraph}\n### Windows\n\n{paragraph}\n## Use\n\n{paragraph}{paragraph}{paragraph}"
    );
    let served = markdown.clone();
    let site = Site::open(move |_, _| {
        Answer::new(200, served.clone()).header("content-type", "text/markdown; charset=utf-8")
    })
    .await;
    let folder = folder();
    let page = web()
        .read(&site.at("/guide"), folder.path(), ROOM)
        .await
        .expect("page should be read");
    let (path, shown) = text(&page);
    assert_eq!(read_back(path), markdown);
    let Shown::Start {
        text,
        bytes,
        lines,
        outline,
    } = shown
    else {
        panic!("a page of {} bytes is shown whole", markdown.len());
    };
    assert_eq!((*bytes, *lines), (markdown.len(), markdown.lines().count()));
    assert!(text.len() <= ROOM.start && markdown.starts_with(text));
    let kept: Vec<&str> = markdown.lines().collect();
    let listed: Vec<&str> = outline
        .headings
        .iter()
        .map(|heading| {
            assert_eq!(kept[heading.line - 1], heading.text);
            heading.text.as_str()
        })
        .collect();
    assert_eq!(listed, ["# Guide", "## Install", "## Use"]);
}

#[tokio::test]
async fn comments_of_a_long_script_are_no_headings() {
    let site = Site::open(|_, _| {
        Answer::new(200, "# comment\necho hi\n".repeat(100)).header("content-type", "text/plain")
    })
    .await;
    let folder = folder();
    let page = web()
        .read(&site.at("/setup.sh"), folder.path(), ROOM)
        .await
        .expect("script should be read");
    assert!(
        matches!(text(&page).1, Shown::Start { outline, .. } if outline.headings.is_empty()),
        "{page:?}"
    );
}

#[tokio::test]
async fn pages_are_decoded_as_they_state() {
    let site = Site::open(|asked, _| {
        let japanese = b"\x93\xfa\x96\x7b\x8c\xea";
        match asked.path.as_str() {
            "/meta" => Answer::html(
                [
                    b"<meta charset=\"Shift_JIS\"><p>".as_slice(),
                    &japanese.repeat(40),
                    b"</p>",
                ]
                .concat(),
            ),
            "/main.rs" => Answer::new(200, "fn main() {}\n").header("content-type", "text/plain"),
            _ => Answer::new(200, japanese.to_vec())
                .header("content-type", "text/plain; charset=shift_jis"),
        }
    })
    .await;
    let (web, folder) = (web(), folder());
    for (path, expected, extension) in [
        ("/meta", "日本語".repeat(40), "md"),
        ("/stated", "日本語".to_owned(), "txt"),
        ("/main.rs", "fn main() {}\n".to_owned(), "rs"),
    ] {
        let page = web
            .read(&site.at(path), folder.path(), ROOM)
            .await
            .expect("page should be read");
        let (kept, shown) = text(&page);
        assert_eq!(*shown, Shown::Whole(expected), "{path}");
        assert_eq!(
            kept.extension().and_then(|end| end.to_str()),
            Some(extension)
        );
    }
}

#[tokio::test]
async fn pdf_is_kept_and_only_its_text_is_shown() {
    let tools = folder();
    let extractor = tools.path().join("pdftotext");
    std::fs::write(&extractor, EXTRACTOR).expect("extractor should be written");
    std::fs::set_permissions(&extractor, std::fs::Permissions::from_mode(0o755))
        .expect("extractor should be executable");
    let site = Site::open(|asked, _| {
        Answer::new(200, format!("%PDF-1.7 {}", asked.path))
            .header("content-type", "application/octet-stream")
    })
    .await;
    let web = Web::builder()
        .client(Client::builder())
        .pdf_tools(tools.path())
        .build();
    let folder = folder();

    let page = web
        .read(&site.at("/paper.pdf"), folder.path(), ROOM)
        .await
        .expect("paper should be read");
    assert_eq!(read_back(&page.original), "%PDF-1.7 /paper.pdf");
    assert_eq!(
        text(&page).1,
        &Shown::Whole(
            "--- page 1 ---\n\nFirst page of the paper.\n\n--- page 2 ---\n\nSecond page of the paper.\n"
                .to_owned()
        )
    );
    assert!(matches!(page.content, Content::Text { pages: Some(2), .. }));

    let scan = web
        .read(&site.at("/scan.pdf"), folder.path(), ROOM)
        .await
        .expect("scan should be kept");
    assert_eq!(
        scan.content,
        Content::Scanned {
            pages: 2,
            renderer: tools.path().join("pdftoppm"),
        }
    );

    let endless = web
        .read(&site.at("/endless.pdf"), folder.path(), ROOM)
        .await
        .expect("endless PDF should be cut off");
    assert!(matches!(endless.content, Content::Text { pages: None, .. }));
    assert!(read_back(text(&endless).0).ends_with("was too long to keep ---\n"));

    let error = web
        .read(&site.at("/broken.pdf"), folder.path(), ROOM)
        .await
        .expect_err("broken PDF has no text");
    assert_eq!(
        error.to_string(),
        "failed to read the PDF: Syntax Error: no trailer"
    );
}

#[tokio::test]
async fn what_is_no_text_is_told_apart() {
    let site = Site::open(|asked, _| match asked.path.as_str() {
        "/plot" => Answer::new(
            200,
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01".to_vec(),
        ),
        "/app" => Answer::html("<title>App</title><div id=root></div><script>go()</script>"),
        _ => Answer::new(200, b"PK\x03\x04\0\0".to_vec()).header("content-type", "application/zip"),
    })
    .await;
    let (web, folder) = (web(), folder());
    let mut contents = Vec::new();
    for path in ["/plot", "/app", "/files.zip"] {
        let page = web
            .read(&site.at(path), folder.path(), ROOM)
            .await
            .expect("page should be read");
        let extension = page.original.extension().and_then(|end| end.to_str());
        contents.push((extension.map(str::to_owned), page.content.clone()));
    }
    assert_eq!(
        contents,
        [
            (Some("png".to_owned()), Content::Picture),
            (
                Some("html".to_owned()),
                Content::Scripted {
                    text: String::new()
                }
            ),
            (
                Some("zip".to_owned()),
                Content::Other {
                    media: "application/zip".to_owned(),
                    bytes: 6
                }
            ),
        ]
    );
}

#[tokio::test]
async fn long_page_of_pictures_is_not_told_whole() {
    let site = Site::open(|_, _| {
        let pictures: String = (0..200)
            .map(|nth| format!("<p><img alt='Picture {nth}' src=/{nth}.png></p>"))
            .collect();
        Answer::html(pictures)
    })
    .await;
    let folder = folder();
    let page = web()
        .read(&site.at("/gallery"), folder.path(), ROOM)
        .await
        .expect("gallery should be read");
    assert!(matches!(text(&page).1, Shown::Start { .. }), "{page:?}");
}

#[tokio::test]
async fn refusals_say_what_stands_in_the_way() {
    let site = Site::open(|asked, _| match asked.path.as_str() {
        "/walled" => Answer::new(403, "<title>Just a moment...</title>"),
        "/hidden" => Answer::html("<p>x</p>").header("cf-mitigated", "challenge"),
        _ => Answer::new(404, "nothing here, not even a captcha"),
    })
    .await;
    let (web, folder) = (web(), folder());
    let refused = async |address: &str| {
        web.read(address, folder.path(), ROOM)
            .await
            .expect_err("page should be refused")
    };
    assert!(matches!(
        refused(&site.at("/walled")).await,
        Error::Barred { .. }
    ));
    assert!(matches!(
        refused(&site.at("/hidden")).await,
        Error::Barred { .. }
    ));
    assert!(matches!(
        refused(&site.at("/gone")).await,
        Error::Status { .. }
    ));
    assert!(matches!(
        refused("file:///etc/passwd").await,
        Error::Address(_)
    ));
    assert!(matches!(refused("example.com").await, Error::Address(_)));
}

#[tokio::test]
async fn local_servers_are_out_of_reach() {
    let site = Site::open(|_, _| Answer::html("<p>internal</p>")).await;
    let folder = folder();
    let address = site.at("/admin");
    let named = address.replace("127.0.0.1", "localhost");
    for address in [address, named] {
        let error = Web::new()
            .read(&address, folder.path(), ROOM)
            .await
            .expect_err("local server should be refused");
        assert!(matches!(error, Error::Private(_)), "{error}");
    }
    assert!(site.asked().is_empty());
}
