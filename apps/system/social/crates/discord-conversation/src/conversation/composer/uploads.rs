use discord_hub::conversation::composer::uploads::picture_offered;
use rikka_clipboard::URI_LIST;
use rikka_ui::{Accept, DragOffer};

pub(crate) fn accepts(offer: &DragOffer) -> Option<Accept> {
    if offer.mimes().iter().any(|mime| mime == URI_LIST) {
        return Some(Accept::copy(URI_LIST));
    }
    picture_offered(offer.mimes()).map(Accept::copy)
}
