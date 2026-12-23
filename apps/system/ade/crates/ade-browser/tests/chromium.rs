use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use ade_browser::{Browser, Engine};
use rikka_picture::SharedGpu;
use rikka_tool::{Function, Reply, Value, json};

const FORM: &str = r#"<!doctype html><title>Order</title>
<h1>Tea</h1>
<label>Name <input id=name value=old></label>
<label>Size <select id=size><option value=s>Small</option><option value=l>Large</option></select></label>
<button onclick="document.getElementById('said').textContent = document.getElementById('name').value + ' takes ' + document.getElementById('size').value">Send</button>
<p id=said>nothing yet</p>
<button onclick="document.title = confirm('Sure?') ? 'yes' : 'no'">Ask</button>
<a href="/other" target="_blank">Elsewhere</a>"#;

const FRAMED: &str = r#"<!doctype html><title>Outside</title><div style="height:120px"></div>
<iframe style="border:7px solid;margin-left:40px" width=400 height=200 src="http://HOST/inside"></iframe>"#;

const INSIDE: &str = r#"<!doctype html><title>Inside</title>
<button style="margin:30px" onclick="this.textContent = 'pressed inside'">Press me</button>"#;

fn served() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let port = listener.local_addr().expect("a local address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream, port));
        }
    });
    port
}

fn serve(mut stream: TcpStream, port: u16) {
    let mut reader = BufReader::new(&stream);
    let mut request = String::new();
    let _ = reader.read_line(&mut request);
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
        line.clear();
    }
    let page = match request.split(' ').nth(1) {
        Some("/framed") => FRAMED.replace("HOST", &format!("localhost:{port}")),
        Some("/inside") => INSIDE.to_owned(),
        Some("/other") => "<title>Other</title><p>another page".to_owned(),
        _ => FORM.to_owned(),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
}

struct Agent {
    browser: Browser,
    tokio: tokio::runtime::Runtime,
}

impl Agent {
    fn new() -> Agent {
        let engine = Engine::new(None, None, |builder, preferences| {
            builder.preferences(preferences).gpu(SharedGpu {
                primary_node: None,
                render_node: None,
                texture_formats: Vec::new(),
            })
        })
        .expect("the engine is set up");
        Agent {
            browser: Browser::new(engine),
            tokio: tokio::runtime::Runtime::new().expect("a runtime"),
        }
    }

    fn function(&self, tool: &str) -> Function {
        let kits = self.browser.shelf().kits();
        let name = format!("Browser_{tool}");
        kits[0]
            .functions()
            .iter()
            .find(|function| function.name() == name)
            .expect("the tool is on the shelf")
            .clone()
    }

    fn call(&self, tool: &str, input: Value) -> Reply {
        let function = self.function(tool);
        self.tokio
            .block_on(function.call(input))
            .unwrap_or_else(|error| panic!("{tool} failed: {error}"))
    }

    fn refused(&self, tool: &str, input: Value) -> String {
        let function = self.function(tool);
        match self.tokio.block_on(function.call(input)) {
            Ok(reply) if reply.is_failed() => reply.text().to_owned(),
            Ok(reply) => panic!("{tool} worked: {}", reply.text()),
            Err(error) => error,
        }
    }

    fn act(&self, steps: Value) -> String {
        self.call("Act", json!({ "steps": steps }))
            .text()
            .to_owned()
    }

    fn run(&self, script: &str) -> Reply {
        self.call("Run", json!({ "script": script }))
    }
}

fn number(shown: &str, line: &str) -> String {
    let shown = shown
        .lines()
        .find(|shown| shown.contains(line))
        .unwrap_or_else(|| panic!("no {line} in\n{shown}"));
    let at = shown.find("[e").expect("the element has a number") + 1;
    let end = shown[at..].find(']').expect("a closed number") + at;
    shown[at..end].to_owned()
}

#[test]
fn a_form_is_filled_and_only_the_change_comes_back() {
    let agent = Agent::new();
    let url = format!("127.0.0.1:{}", served());
    let page = agent.call("Open", json!({ "url": url })).text().to_owned();
    assert!(page.contains("heading \"Tea\""), "{page}");
    let sent = agent.act(json!([
        { "op": "type", "target": number(&page, "textbox"), "text": "Rin" },
        { "op": "select", "target": number(&page, "\"Size\""), "values": ["Large"] },
        { "op": "click", "target": number(&page, "button \"Send\"") },
    ]));
    assert!(sent.contains("Rin takes l"), "{sent}");
    assert!(
        !sent.contains("heading"),
        "unchanged lines stay out: {sent}"
    );
    let quiet = agent.act(json!([{ "op": "hover", "target": [5, 5] }]));
    assert!(quiet.contains("Nothing on the page changed"), "{quiet}");
}

#[test]
fn an_element_goes_with_its_document() {
    let agent = Agent::new();
    let port = served();
    let page = agent
        .call("Open", json!({ "url": format!("127.0.0.1:{port}") }))
        .text()
        .to_owned();
    let old = number(&page, "button \"Send\"");
    let next = agent
        .call(
            "Open",
            json!({ "url": format!("http://localhost:{port}/inside") }),
        )
        .text()
        .to_owned();
    assert_ne!(number(&next, "button \"Press me\""), old);
    let refused = agent.refused(
        "Act",
        json!({ "steps": [{ "op": "click", "target": old }] }),
    );
    assert!(refused.contains("look at the page again"), "{refused}");
}

#[test]
fn a_script_nobody_waits_for_stops() {
    let agent = Agent::new();
    let url = format!("http://127.0.0.1:{}", served());
    agent.call("Open", json!({ "url": url }));
    let script = "await page(() => { document.title = 'began'; }); await sleep(2);
        await page(() => { document.title = 'went on'; });";
    let running = agent.function("Run").call(json!({ "script": script }));
    let given_up = agent.tokio.block_on(async {
        tokio::time::timeout(Duration::from_secs(1), running)
            .await
            .is_err()
    });
    assert!(given_up);
    let title = agent.run("await sleep(3); return await page(() => document.title);");
    assert_eq!(title.text(), "began");
}

#[test]
fn a_dialog_waits_for_its_answer() {
    let agent = Agent::new();
    let url = format!("127.0.0.1:{}", served());
    let page = agent.call("Open", json!({ "url": url })).text().to_owned();
    let asked = agent.act(json!([{ "op": "click", "target": number(&page, "button \"Ask\"") }]));
    assert!(asked.contains("Sure?"), "{asked}");
    assert!(agent.browser.tabs()[0].dialog.is_some());
    let answered = agent.act(json!([{ "op": "dialog", "accept": true }]));
    assert!(answered.contains("\"yes\""), "{answered}");
}

#[test]
fn a_frame_of_another_site_is_worked_like_the_page() {
    let agent = Agent::new();
    let url = format!("127.0.0.1:{}/framed", served());
    let page = agent.call("Open", json!({ "url": url })).text().to_owned();
    let pressed = agent.act(json!([
        { "op": "click", "target": number(&page, "button \"Press me\"") },
    ]));
    assert!(pressed.contains("pressed inside"), "{pressed}");
}

#[test]
fn a_link_to_a_new_tab_makes_it_the_active_one() {
    let agent = Agent::new();
    let url = format!("127.0.0.1:{}", served());
    let page = agent.call("Open", json!({ "url": url })).text().to_owned();
    agent.act(json!([
        { "op": "click", "target": number(&page, "link \"Elsewhere\"") },
        { "op": "wait", "seconds": 1 },
    ]));
    let tabs = agent.browser.tabs();
    assert_eq!(tabs.len(), 2);
    assert!(tabs[1].active);
    let text = agent.call("Look", json!({ "show": "text" }));
    assert!(text.text().contains("another page"), "{}", text.text());
}

#[test]
fn a_script_works_pages_and_keeps_its_state() {
    let agent = Agent::new();
    let url = format!("http://127.0.0.1:{}", served());
    let ran = agent.run(&format!(
        "await goto('{url}');
         state.labels = await page(() => [...document.querySelectorAll('button')].map(button => button.textContent));
         const size = await look('picture');
         console.log('wide', size.width);
         return (await cdp('Page.getLayoutMetrics')).cssVisualViewport.clientWidth;"
    ));
    assert_eq!(ran.text(), "wide 1280\n1280");
    assert_eq!(ran.images().len(), 1);
    let kept = agent.run("return state.labels.join('+')");
    assert_eq!(kept.text(), "Send+Ask");
    let failed = agent.run("console.log('before'); throw new Error('stopped here')");
    assert!(
        failed
            .text()
            .starts_with("before\nfailed: Error: stopped here")
    );
}

#[test]
fn conversations_have_their_own_tabs() {
    let agent = Agent::new();
    let other = Arc::new(agent.browser.isolated());
    agent.call("Open", json!({ "url": "about:blank" }));
    assert_eq!(agent.browser.tabs().len(), 1);
    assert!(other.tabs().is_empty());
}
