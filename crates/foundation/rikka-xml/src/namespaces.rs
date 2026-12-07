use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

const XML_PREFIX: &str = "xml";
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
const DECLARATION: &str = "xmlns";

#[derive(Clone, Debug)]
pub(crate) enum Uri<'a> {
    Borrowed(&'a str),
    Shared(Arc<str>),
}

impl Uri<'_> {
    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Borrowed(uri) => uri,
            Self::Shared(uri) => uri,
        }
    }
}

impl<'a> From<Cow<'a, str>> for Uri<'a> {
    fn from(uri: Cow<'a, str>) -> Self {
        match uri {
            Cow::Borrowed(uri) => Self::Borrowed(uri),
            Cow::Owned(uri) => Self::Shared(Arc::from(uri)),
        }
    }
}

impl PartialEq for Uri<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Uri<'_> {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declaration<'a> {
    pub(crate) prefix: Option<&'a str>,
    pub(crate) uri: Uri<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role<'a> {
    Declares(Option<&'a str>),
    Attribute,
}

impl<'a> Role<'a> {
    pub(crate) fn of(name: &'a str) -> Self {
        match name.split_once(':') {
            None if name == DECLARATION => Self::Declares(None),
            Some((DECLARATION, prefix)) => Self::Declares(Some(prefix)),
            _ => Self::Attribute,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Scopes<'a> {
    declared: Vec<Declaration<'a>>,
    innermost: HashMap<Option<&'a str>, Vec<usize>>,
}

impl<'a> Scopes<'a> {
    pub(crate) fn depth(&self) -> usize {
        self.declared.len()
    }

    pub(crate) fn declare(&mut self, declarations: &[Declaration<'a>]) {
        for declaration in declarations {
            self.innermost
                .entry(declaration.prefix)
                .or_default()
                .push(self.declared.len());
            self.declared.push(declaration.clone());
        }
    }

    pub(crate) fn leave(&mut self, depth: usize) {
        for declaration in self.declared.drain(depth..) {
            if let Some(shadowing) = self.innermost.get_mut(&declaration.prefix) {
                shadowing.pop();
            }
        }
    }

    pub(crate) fn resolve(&self, prefix: Option<&str>) -> Resolved<'a> {
        if prefix == Some(XML_PREFIX) {
            return Resolved::Namespace(Uri::Borrowed(XML_NAMESPACE));
        }
        let found = self
            .innermost
            .get(&prefix)
            .and_then(|shadowing| shadowing.last())
            .map(|&index| &self.declared[index]);
        match (found, prefix) {
            (Some(declaration), _) if !declaration.uri.as_str().is_empty() => {
                Resolved::Namespace(declaration.uri.clone())
            }
            (None, Some(_)) => Resolved::Undeclared,
            _ => Resolved::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Resolved<'a> {
    Namespace(Uri<'a>),
    None,
    Undeclared,
}
