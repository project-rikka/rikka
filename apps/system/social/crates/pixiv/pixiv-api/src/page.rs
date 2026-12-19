#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cursor(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<Cursor>,
}

impl<T> Default for Page<T> {
    fn default() -> Page<T> {
        Page {
            items: Vec::new(),
            next: None,
        }
    }
}

impl<T> Page<T> {
    #[must_use]
    pub fn new(items: Vec<T>, next: Option<Cursor>) -> Page<T> {
        Page { items, next }
    }

    pub fn append(&mut self, more: Page<T>) {
        self.items.extend(more.items);
        self.next = more.next;
    }
}
