use std::collections::HashSet;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rikka_tool::{Image, Reply};
use serde_json::{Value, json};

use crate::Told;
use crate::browser::Inner;
use crate::elements;
use crate::order::Look;
use crate::tab::Tab;

const LONGEST_SIDE: f64 = 1568.0;
const MOST_ZOOM: f64 = 3.0;
const LONGEST_TEXT: usize = 24_000;
const MOST_CHANGED: f32 = 0.6;

pub(crate) async fn open(browser: &Arc<Inner>, url: &str, new_tab: bool) -> Told<Reply> {
    let current = browser.tab(None).filter(|_| !new_tab);
    let tab = match current {
        Some(tab) => tab,
        None => browser.new_tab()?,
    };
    tab.devtools().await?;
    go(&tab, url).await?;
    look(&tab, &Look::Elements { within: None }).await
}

pub(crate) async fn go(tab: &Arc<Tab>, url: &str) -> Told<()> {
    let navigated = tab
        .unless_held(tab.call("Page.navigate", json!({ "url": url })))
        .await;
    if let Some(navigated) = navigated {
        let navigated = navigated?;
        if let Some(error) = navigated["errorText"].as_str()
            && navigated["isDownload"] != true
        {
            return Err(format!("{url} did not open: {error}"));
        }
    }
    tab.settle().await;
    Ok(())
}

pub(crate) async fn look(tab: &Arc<Tab>, look: &Look) -> Told<Reply> {
    if let Some(held) = held(tab) {
        return Ok(Reply::new(held));
    }
    match look {
        Look::Elements { within } => {
            let element = match within {
                Some(within) => Some(tab.elements.lock().get(within)?),
                None => None,
            };
            let lines = elements::read(tab, element.as_ref()).await?;
            let shown = lines.join("\n");
            if element.is_none() {
                *tab.seen.lock() = lines;
            }
            Ok(Reply::new(format!("{}\n{shown}", header(tab).await)))
        }
        Look::Text { from } => text(tab, *from).await,
        Look::Picture { region } => picture(tab, *region).await,
    }
}

pub(crate) async fn changes(tab: &Arc<Tab>) -> Told<Reply> {
    if let Some(held) = held(tab) {
        return Ok(Reply::new(held));
    }
    let lines = elements::read(tab, None).await?;
    let before = std::mem::replace(&mut *tab.seen.lock(), lines.clone());
    let header = header(tab).await;
    let old: HashSet<&str> = before.iter().map(|line| line.trim_start()).collect();
    let new: HashSet<&str> = lines.iter().map(|line| line.trim_start()).collect();
    let added: Vec<&str> = lines
        .iter()
        .map(|line| line.trim_start())
        .filter(|line| !old.contains(line))
        .collect();
    let gone = before
        .iter()
        .filter(|line| !new.contains(line.trim_start()))
        .count();
    if added.is_empty() && gone == 0 {
        return Ok(Reply::new(format!(
            "{header}\nNothing on the page changed."
        )));
    }
    if added.len() as f32 > lines.len() as f32 * MOST_CHANGED {
        return Ok(Reply::new(format!("{header}\n{}", lines.join("\n"))));
    }
    Ok(Reply::new(format!(
        "{header}\nNew or different ({gone} earlier lines are gone):\n{}",
        added.join("\n")
    )))
}

fn held(tab: &Tab) -> Option<String> {
    tab.dialog(|dialog| {
        format!(
            "The page waits for its {:?} dialog: \"{}\". Answer it with the `dialog` step.",
            dialog.kind, dialog.message
        )
    })
}

async fn header(tab: &Tab) -> String {
    let page = tab.page();
    let loading = match page.loading {
        true => " (still loading)".to_owned(),
        false => String::new(),
    };
    let place = tab
        .read(
            "[innerWidth, innerHeight, Math.round(scrollY), document.documentElement.scrollHeight]",
        )
        .await
        .ok()
        .map(|place| {
            format!(
                "\nviewport {}x{}, scrolled {} of {} px",
                place[0], place[1], place[2], place[3]
            )
        })
        .unwrap_or_default();
    format!(
        "tab {}: \"{}\" {}{loading}{place}",
        tab.id, page.title, page.uri
    )
}

async fn text(tab: &Arc<Tab>, from: usize) -> Told<Reply> {
    let read = tab
        .read("document.body ? document.body.innerText : ''")
        .await?;
    let whole = read.as_str().unwrap_or_default();
    let length = whole.chars().count();
    let part: String = whole.chars().skip(from).take(LONGEST_TEXT).collect();
    let end = from + part.chars().count();
    let more = match end < length {
        true => format!("\n(characters {from} to {end} of {length}; go on with `from` {end})"),
        false => String::new(),
    };
    Ok(Reply::new(format!("{}\n\n{part}{more}", header(tab).await)))
}

async fn picture(tab: &Arc<Tab>, region: Option<[f32; 4]>) -> Told<Reply> {
    let (image, width, height) = capture(tab, region).await?;
    let said = match region {
        Some(_) => format!("the region at {width:.0}x{height:.0}"),
        None => {
            format!("picture {width:.0}x{height:.0}; points in steps are pixels of this picture")
        }
    };
    Ok(Reply::new(format!("{}\n{said}", header(tab).await)).image(image))
}

pub(crate) async fn capture(tab: &Arc<Tab>, region: Option<[f32; 4]>) -> Told<(Image, f64, f64)> {
    let metrics = tab.call("Page.getLayoutMetrics", json!({})).await?;
    let view = &metrics["cssVisualViewport"];
    let length = |name: &str| view[name].as_f64().unwrap_or_default();
    let ratio = tab
        .read("devicePixelRatio")
        .await?
        .as_f64()
        .filter(|ratio| *ratio > 0.0)
        .unwrap_or(1.0);
    let before = *tab.picture_scale.lock();
    let ([x, y, width, height], most) = match region {
        Some(region) => (region.map(|side| f64::from(side) / before), MOST_ZOOM),
        None => (
            [0.0, 0.0, length("clientWidth"), length("clientHeight")],
            1.0,
        ),
    };
    let scale = (LONGEST_SIDE / width.max(height).max(1.0)).min(most);
    if region.is_none() {
        *tab.picture_scale.lock() = scale;
    }
    let captured = tab
        .call(
            "Page.captureScreenshot",
            json!({
                "format": "png",
                "clip": {
                    "x": length("pageX") + x,
                    "y": length("pageY") + y,
                    "width": width,
                    "height": height,
                    "scale": scale / ratio,
                },
            }),
        )
        .await?;
    let data = match &captured["data"] {
        Value::String(data) => STANDARD
            .decode(data)
            .map(Image::png)
            .map_err(|error| format!("the picture could not be read: {error}"))?,
        _ => return Err("the page gave no picture".to_owned()),
    };
    Ok((data, width * scale, height * scale))
}
