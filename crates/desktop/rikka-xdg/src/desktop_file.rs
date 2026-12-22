use std::fmt;

const RESERVED: &[char] = &[
    ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')',
    '`',
];

#[derive(Clone, Debug)]
#[must_use]
pub struct DesktopFile {
    name: String,
    exec: String,
    fields: Vec<(&'static str, String)>,
}

impl DesktopFile {
    pub fn new(name: impl Into<String>, argv: &[impl AsRef<str>]) -> DesktopFile {
        DesktopFile {
            name: name.into(),
            exec: exec_line(argv),
            fields: Vec::new(),
        }
    }

    pub fn comment(self, comment: impl AsRef<str>) -> DesktopFile {
        self.string("Comment", comment.as_ref())
    }

    pub fn icon(self, icon: impl AsRef<str>) -> DesktopFile {
        self.string("Icon", icon.as_ref())
    }

    pub fn startup_wm_class(self, class: impl AsRef<str>) -> DesktopFile {
        self.string("StartupWMClass", class.as_ref())
    }

    pub fn categories(self, categories: &[impl AsRef<str>]) -> DesktopFile {
        self.list("Categories", categories)
    }

    pub fn keywords(self, keywords: &[impl AsRef<str>]) -> DesktopFile {
        self.list("Keywords", keywords)
    }

    pub fn startup_notify(self, notify: bool) -> DesktopFile {
        self.raw("StartupNotify", notify.to_string())
    }

    fn string(self, key: &'static str, value: &str) -> DesktopFile {
        self.raw(key, escape(value))
    }

    fn list(self, key: &'static str, items: &[impl AsRef<str>]) -> DesktopFile {
        let value = list_value(items.iter().map(AsRef::as_ref));
        self.raw(key, value)
    }

    fn raw(mut self, key: &'static str, value: String) -> DesktopFile {
        self.fields.retain(|(known, _)| *known != key);
        self.fields.push((key, value));
        self
    }
}

impl fmt::Display for DesktopFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "[Desktop Entry]")?;
        writeln!(formatter, "Type=Application")?;
        writeln!(formatter, "Version=1.5")?;
        writeln!(formatter, "Name={}", escape(&self.name))?;
        writeln!(formatter, "Exec={}", escape(&self.exec))?;
        for (key, value) in &self.fields {
            writeln!(formatter, "{key}={value}")?;
        }
        Ok(())
    }
}

fn list_value<'a>(items: impl Iterator<Item = &'a str>) -> String {
    let mut value = String::new();
    for item in items {
        value.push_str(&escape(item).replace(';', "\\;"));
        value.push(';');
    }
    value
}

fn exec_line(argv: &[impl AsRef<str>]) -> String {
    let mut line = String::new();
    for (index, argument) in argv.iter().enumerate() {
        if index > 0 {
            line.push(' ');
        }
        let argument = argument.as_ref().replace('%', "%%");
        if !argument.is_empty() && !argument.contains(RESERVED) {
            line.push_str(&argument);
            continue;
        }
        line.push('"');
        for ch in argument.chars() {
            if matches!(ch, '"' | '`' | '$' | '\\') {
                line.push('\\');
            }
            line.push(ch);
        }
        line.push('"');
    }
    line
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let last = value.chars().count().saturating_sub(1);
    for (index, ch) in value.chars().enumerate() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ' ' if index == 0 || index == last => out.push_str("\\s"),
            ch => out.push(ch),
        }
    }
    out
}
