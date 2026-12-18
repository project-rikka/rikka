use rikka_emoji::Catalog;

#[derive(Debug)]
pub struct Found {
    pub text: &'static str,
    pub code: String,
}

pub fn search(query: &str, most: usize) -> Vec<Found> {
    let catalogue = Catalog::current();
    catalogue
        .search(query)
        .into_iter()
        .take(most)
        .filter_map(|index| catalogue.get(index))
        .map(|emoji| Found {
            text: emoji.text,
            code: emoji.code.clone(),
        })
        .collect()
}
