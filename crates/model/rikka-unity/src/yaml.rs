#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Scalar(String),
    Map(Vec<(String, Value)>),
    List(Vec<Value>),
}

impl Value {
    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        self.entries()
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Scalar(text) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn number(&self) -> Option<f32> {
        self.text()?.parse().ok()
    }

    pub(crate) fn integer(&self) -> Option<i64> {
        self.text()?.parse().ok()
    }

    pub(crate) fn entries(&self) -> &[(String, Value)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    pub(crate) fn items(&self) -> &[Value] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) class: u32,
    pub(crate) id: i64,
    pub(crate) stripped: bool,
}

impl Tag {
    fn parse(header: &str) -> Option<Self> {
        let mut words = header.split_whitespace();
        let class = words.next()?.strip_prefix("!u!")?.parse().ok()?;
        let id = words.next()?.strip_prefix('&')?.parse().ok()?;
        Some(Self {
            class,
            id,
            stripped: words.next() == Some("stripped"),
        })
    }
}

pub(crate) fn documents(source: &str) -> Vec<Value> {
    tagged(source).into_iter().map(|(_, value)| value).collect()
}

pub(crate) fn tagged(source: &str) -> Vec<(Option<Tag>, Value)> {
    let mut documents = Vec::new();
    let mut lines = Vec::new();
    let mut tag = None;
    for raw in source.trim_start_matches('\u{feff}').lines() {
        if let Some(header) = raw.strip_prefix("---") {
            finish(&mut lines, tag, &mut documents);
            tag = Tag::parse(header);
            continue;
        }
        let text = raw.trim_end();
        let content = text.trim_start_matches(' ');
        if raw.starts_with('%') || content.is_empty() || content.starts_with('#') {
            continue;
        }
        lines.push(Line {
            indent: text.len() - content.len(),
            text: content,
        });
    }
    finish(&mut lines, tag, &mut documents);
    documents
}

fn finish<'a>(
    lines: &mut Vec<Line<'a>>,
    tag: Option<Tag>,
    documents: &mut Vec<(Option<Tag>, Value)>,
) {
    if lines.is_empty() {
        return;
    }
    let mut parser = Parser {
        lines: std::mem::take(lines),
        at: 0,
    };
    documents.push((tag, parser.block()));
}

#[derive(Clone, Copy)]
struct Line<'a> {
    indent: usize,
    text: &'a str,
}

struct Parser<'a> {
    lines: Vec<Line<'a>>,
    at: usize,
}

impl Parser<'_> {
    fn block(&mut self) -> Value {
        match self.lines.get(self.at).copied() {
            Some(line) if is_item(line.text) => self.list(line.indent),
            Some(line) => self.map(line.indent),
            None => Value::Scalar(String::new()),
        }
    }

    fn map(&mut self, indent: usize) -> Value {
        let mut entries = Vec::new();
        while let Some(line) = self.lines.get(self.at).copied() {
            if line.indent < indent || (line.indent == indent && is_item(line.text)) {
                break;
            }
            self.at += 1;
            let Some((key, rest)) = split_key(line.text).filter(|_| line.indent == indent) else {
                continue;
            };
            let value = match rest.is_empty() {
                false => inline(rest),
                true => match self.lines.get(self.at) {
                    Some(next)
                        if next.indent > indent
                            || (next.indent == indent && is_item(next.text)) =>
                    {
                        self.block()
                    }
                    _ => Value::Scalar(String::new()),
                },
            };
            entries.push((key.to_owned(), value));
        }
        Value::Map(entries)
    }

    fn list(&mut self, indent: usize) -> Value {
        let mut items = Vec::new();
        while let Some(line) = self.lines.get(self.at).copied() {
            if line.indent != indent || !is_item(line.text) {
                break;
            }
            let rest = line.text[1..].trim_start();
            if rest.is_empty() {
                self.at += 1;
                items.push(match self.lines.get(self.at) {
                    Some(next) if next.indent > indent => self.block(),
                    _ => Value::Scalar(String::new()),
                });
            } else if !starts_inline(rest) && split_key(rest).is_some() {
                let nested = indent + line.text.len() - rest.len();
                self.lines[self.at] = Line {
                    indent: nested,
                    text: rest,
                };
                items.push(self.map(nested));
            } else {
                self.at += 1;
                items.push(inline(rest));
                while self
                    .lines
                    .get(self.at)
                    .is_some_and(|wrapped| wrapped.indent > indent)
                {
                    self.at += 1;
                }
            }
        }
        Value::List(items)
    }
}

fn character(chars: &mut std::str::CharIndices<'_>, digits: usize) -> char {
    let code = chars.take(digits).fold(0, |code, (_, digit)| {
        code * 16 + digit.to_digit(16).unwrap_or(0)
    });
    char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

fn starts_inline(text: &str) -> bool {
    text.starts_with(['{', '[', '\'', '"'])
}

fn split_key(text: &str) -> Option<(&str, &str)> {
    match text.split_once(": ") {
        Some((key, rest)) => Some((key, rest.trim())),
        None => text.strip_suffix(':').map(|key| (key, "")),
    }
}

fn inline(text: &str) -> Value {
    match starts_inline(text) {
        true => Flow { text, at: 0 }.value(),
        false => Value::Scalar(text.to_owned()),
    }
}

struct Flow<'a> {
    text: &'a str,
    at: usize,
}

impl Flow<'_> {
    fn value(&mut self) -> Value {
        self.skip_spaces();
        match self.peek() {
            Some('{') => {
                self.at += 1;
                let mut entries = Vec::new();
                while self.open('}') {
                    let key = self.token(&[':', ',', '}']);
                    if self.peek() == Some(':') {
                        self.at += 1;
                    }
                    let value = self.value();
                    entries.push((key, value));
                    self.separator();
                }
                Value::Map(entries)
            }
            Some('[') => {
                self.at += 1;
                let mut items = Vec::new();
                while self.open(']') {
                    items.push(self.value());
                    self.separator();
                }
                Value::List(items)
            }
            _ => Value::Scalar(self.token(&[',', '}', ']'])),
        }
    }

    fn open(&mut self, close: char) -> bool {
        self.skip_spaces();
        match self.peek() {
            None => false,
            Some(found) if found == close => {
                self.at += 1;
                false
            }
            Some(_) => true,
        }
    }

    fn separator(&mut self) {
        self.skip_spaces();
        if self.peek() == Some(',') {
            self.at += 1;
        }
    }

    fn token(&mut self, stops: &[char]) -> String {
        self.skip_spaces();
        match self.peek() {
            Some(quote @ ('\'' | '"')) => {
                self.at += 1;
                self.quoted(quote)
            }
            _ => {
                let rest = &self.text[self.at..];
                let end = rest.find(stops).unwrap_or(rest.len());
                self.at += end;
                rest[..end].trim().to_owned()
            }
        }
    }

    fn quoted(&mut self, quote: char) -> String {
        let mut text = String::new();
        let mut chars = self.text[self.at..].char_indices();
        while let Some((offset, found)) = chars.next() {
            match found {
                '\\' if quote == '"' => {
                    if let Some((_, escaped)) = chars.next() {
                        let mut code = |digits| character(&mut chars, digits);
                        text.push(match escaped {
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            '0' => '\0',
                            'x' => code(2),
                            'u' => code(4),
                            'U' => code(8),
                            other => other,
                        });
                    }
                }
                found if found == quote => {
                    let following = self.text[self.at + offset + 1..].chars().next();
                    if quote == '\'' && following == Some('\'') {
                        chars.next();
                        text.push('\'');
                        continue;
                    }
                    self.at += offset + 1;
                    return text;
                }
                other => text.push(other),
            }
        }
        self.at = self.text.len();
        text
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn skip_spaces(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
    }
}
