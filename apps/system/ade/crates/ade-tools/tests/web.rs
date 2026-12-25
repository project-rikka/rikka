use ade_tools::WEB_FETCH;
use ade_web::Web;
use rikka_llm::json;
use rikka_net::Client;
use rikka_test_llm::{Reply, Server};

use crate::support::Project;

fn project() -> Project {
    Project::fitted(|setup| setup.web(Web::builder().client(Client::builder()).build()))
}

fn site(body: String) -> Server {
    Server::routed(move |_| Reply::text(200, &body))
}

#[tokio::test]
async fn long_page_costs_its_start_and_leaves_the_rest_in_a_file() {
    let line = "A fact that nobody asked about yet.\n".repeat(20);
    let page = format!(
        "# Manual\n\n{line}{}",
        (1..=60)
            .map(|chapter| format!("\n## Chapter {chapter}\n\n{line}"))
            .collect::<String>()
    );
    let site = site(page.clone());
    let project = project();
    let address = format!("{}/manual.md", site.url());

    let reply = project
        .call(WEB_FETCH, json!({ "url": address }))
        .await
        .expect("page should be read");
    let told = reply.text();
    assert!(told.starts_with(&address), "{told}");
    assert!(told.len() < 8_000, "{} bytes", told.len());

    let saved = told
        .lines()
        .find_map(|line| line.strip_prefix("Whole text: ")?.split(' ').next())
        .expect("reply should name the saved text");
    assert!(saved.starts_with(".rikka/tmp/web/"), "{saved}");
    assert_eq!(project.read(saved), page);
    assert_eq!(project.read(".rikka/tmp/web/.gitignore"), "*\n");

    assert!(told.contains("\n… and 1 more\n"), "{told}");
    let (line, heading) = told
        .lines()
        .find(|line| line.ends_with("## Chapter 40"))
        .and_then(|line| line.split_once(": "))
        .expect("outline should list the chapter");
    let line: usize = line.parse().expect("outline should number its lines");
    assert_eq!(page.lines().nth(line - 1), Some(heading));
}

#[tokio::test]
async fn short_page_is_told_whole() {
    let site = site("fn main() {}\n".to_owned());
    let project = project();
    let address = format!("{}/main.rs", site.url());
    let reply = project
        .call(WEB_FETCH, json!({ "url": address }))
        .await
        .expect("page should be read");
    assert_eq!(reply.text(), format!("{address}\n\nfn main() {{}}\n"));
}
