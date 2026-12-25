use std::borrow::Cow;

use crate::document::Element;

const TEX: &str = "application/x-tex";
const DISPLAY_STYLE: &str = "\\displaystyle";

pub(super) fn tex(math: Element<'_>) -> Option<String> {
    let annotated = math
        .descendants()
        .find(|element| {
            element.name() == "annotation" && element.attribute("encoding").as_deref() == Some(TEX)
        })
        .map(|annotation| annotation.text().collect::<String>());
    let written = annotated
        .or_else(|| math.attribute("alttext").map(Cow::into_owned))
        .unwrap_or_else(|| math.text().collect());
    let bare = bare(written.trim());
    (!bare.is_empty()).then(|| match math.attribute("display").as_deref() {
        Some("block") => format!("$${bare}$$"),
        _ => format!("${bare}$"),
    })
}

fn bare(formula: &str) -> &str {
    formula
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
        .and_then(|inner| inner.trim_start().strip_prefix(DISPLAY_STYLE))
        .map_or(formula, str::trim)
}
