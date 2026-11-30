use proton_vaults::Entry;
use rikka_proton_pass::{ItemId, ShareId};
use rikka_ui::{Accept, DragOffer, Offer};

const KIND: &str = "application/x-rikka-proton-pass-item";

pub(crate) fn mime() -> String {
    format!("{KIND};pid={}", std::process::id())
}

pub(crate) fn offer(entry: &Entry) -> Offer {
    Offer::new()
        .with(
            mime(),
            format!("{}\n{}", entry.share, entry.id).into_bytes(),
        )
        .with_text(&entry.title)
}

pub(crate) fn accepts(offer: &DragOffer) -> Option<Accept> {
    let mime = mime();
    offer.offers(&mime).then(|| Accept::moving(mime))
}

pub(crate) fn read(offer: &DragOffer) -> Option<(ShareId, ItemId)> {
    let bytes = offer.read(&mime())?;
    let text = String::from_utf8(bytes).ok()?;
    let (share, id) = text.split_once('\n')?;
    Some((ShareId::from(share), ItemId::from(id)))
}
