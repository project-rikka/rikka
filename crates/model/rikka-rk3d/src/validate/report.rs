use std::collections::BTreeMap;
use std::fmt;

const LISTED: usize = 100;

/// The way in which a document contradicts itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Problem {
    /// Something is named that does not exist or may not be used there.
    BrokenReference,
    DuplicateKey,
    /// Parents, outfits, constraints or expressions lead back to themselves.
    Cycle,
    /// The arrays of a mesh contradict each other.
    BrokenMesh,
    BrokenImage,
    InvalidValue,
}

/// One contradiction: the document, the element inside it, and what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub document: String,
    pub element: String,
    pub reason: String,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.element.is_empty() {
            true => write!(f, "{}: {}", self.document, self.reason),
            false => write!(f, "{} {}: {}", self.document, self.element, self.reason),
        }
    }
}

/// The first hundred contradictions of one kind and how many there are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub places: Vec<Place>,
    pub total: usize,
}

/// What validation found, by kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    found: BTreeMap<Problem, Problems>,
}

impl Report {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Problem, &Problems)> {
        self.found
            .iter()
            .map(|(&problem, problems)| (problem, problems))
    }

    #[must_use]
    pub fn of(&self, problem: Problem) -> Option<&Problems> {
        self.found.get(&problem)
    }

    pub(crate) fn add(
        &mut self,
        problem: Problem,
        document: &str,
        element: impl fmt::Display,
        reason: impl Into<String>,
    ) {
        let problems = self.found.entry(problem).or_default();
        problems.total += 1;
        if problems.places.len() < LISTED {
            problems.places.push(Place {
                document: document.to_owned(),
                element: element.to_string(),
                reason: reason.into(),
            });
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total: usize = self.found.values().map(|problems| problems.total).sum();
        match self
            .found
            .values()
            .find_map(|problems| problems.places.first())
        {
            Some(first) if total == 1 => write!(f, "{first}"),
            Some(first) => write!(f, "{first} (and {} more)", total - 1),
            None => f.write_str("nothing is wrong"),
        }
    }
}
