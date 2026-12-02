use ade_mcp::{Catalog, Hub, Place, Server, Stdio};
use rikka_agent::Function;
use rikka_llm::{Value, json};
use tempfile::TempDir;

const MISSING: &str = "/nonexistent/rikka-mcp-test-server";

struct Ground {
    _folder: TempDir,
    hub: Hub,
    tool: Function,
}

impl Ground {
    fn open() -> Ground {
        let folder = tempfile::tempdir().expect("temp dir should be created");
        let hub = Hub::builder()
            .place(
                Place::new("personal", folder.path().join("home/mcp.json"))
                    .with_description("every project of this person"),
            )
            .place(Place::new(
                "project",
                folder.path().join("project/.mcp.json"),
            ))
            .folder(folder.path())
            .build();
        let tool = hub.tool();

        Ground {
            _folder: folder,
            hub,
            tool,
        }
    }

    async fn call(&self, input: Value) -> Result<String, String> {
        self.tool
            .call(input)
            .await
            .map(|reply| reply.text().to_owned())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn list_hides_values() {
    let ground = Ground::open();
    let server = Server::new(
        "secrets",
        Stdio::new(MISSING)
            .variable("PLAIN", "hunter2")
            .variable("FROM_ENVIRONMENT", "${SOME_TOKEN}"),
    );
    ground
        .hub
        .save_catalog("personal", Catalog::from_servers([server]))
        .await
        .expect("file should be written");

    let listed = ground
        .call(json!({ "action": "list" }))
        .await
        .expect("listing should succeed");

    assert!(!listed.contains("hunter2"), "{listed}");
    assert!(listed.contains("PLAIN=(hidden)"), "{listed}");
    assert!(
        listed.contains("FROM_ENVIRONMENT=${SOME_TOKEN}"),
        "{listed}"
    );
}
