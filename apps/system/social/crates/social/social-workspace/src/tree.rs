use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Axis {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Half {
    First,
    Second,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Tree<T> {
    Leaf(T),
    Split {
        axis: Axis,
        ratio: f32,
        first: Box<Tree<T>>,
        second: Box<Tree<T>>,
    },
}

impl<T> Tree<T> {
    pub fn leaves(&self) -> Vec<&T> {
        let mut leaves = Vec::new();
        self.gather(&mut leaves);
        leaves
    }

    fn gather<'a>(&'a self, into: &mut Vec<&'a T>) {
        match self {
            Tree::Leaf(leaf) => into.push(leaf),
            Tree::Split { first, second, .. } => {
                first.gather(into);
                second.gather(into);
            }
        }
    }

    #[must_use]
    pub fn count(&self) -> usize {
        match self {
            Tree::Leaf(_) => 1,
            Tree::Split { first, second, .. } => first.count() + second.count(),
        }
    }

    pub fn map<U>(&self, mut convert: impl FnMut(&T) -> U) -> Tree<U> {
        self.map_with(&mut convert)
    }

    fn map_with<U>(&self, convert: &mut impl FnMut(&T) -> U) -> Tree<U> {
        match self {
            Tree::Leaf(leaf) => Tree::Leaf(convert(leaf)),
            Tree::Split {
                axis,
                ratio,
                first,
                second,
            } => Tree::Split {
                axis: *axis,
                ratio: *ratio,
                first: Box::new(first.map_with(convert)),
                second: Box::new(second.map_with(convert)),
            },
        }
    }

    pub fn at(&self, path: &[Half]) -> Option<&Tree<T>> {
        let Some((step, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Tree::Leaf(_) => None,
            Tree::Split { first, second, .. } => match step {
                Half::First => first.at(rest),
                Half::Second => second.at(rest),
            },
        }
    }

    pub(crate) fn at_mut(&mut self, path: &[Half]) -> Option<&mut Tree<T>> {
        let Some((step, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Tree::Leaf(_) => None,
            Tree::Split { first, second, .. } => match step {
                Half::First => first.at_mut(rest),
                Half::Second => second.at_mut(rest),
            },
        }
    }
}

impl<T: PartialEq> Tree<T> {
    pub fn path_to(&self, wanted: &T) -> Option<Vec<Half>> {
        match self {
            Tree::Leaf(leaf) => (leaf == wanted).then(Vec::new),
            Tree::Split { first, second, .. } => {
                if let Some(mut path) = first.path_to(wanted) {
                    path.insert(0, Half::First);
                    return Some(path);
                }
                let mut path = second.path_to(wanted)?;
                path.insert(0, Half::Second);
                Some(path)
            }
        }
    }
}
