//! In what order the pictures of a window lie among what its child windows
//! painted.

/// A window of a tree, which comes after the one it is in and after all that lies
/// below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leaf {
    pub window: u32,
    /// The window it is a child of, or its own number for the topmost one.
    pub within: u32,
    /// Whether anything was painted into it that can be seen.
    pub is_painted: bool,
    /// Whether what it shows is kept apart from the topmost window, so that it can
    /// be blended over what lies below.
    pub is_apart: bool,
    /// Whether it shows pictures, above what was painted into it and below its
    /// children.
    pub has_pictures: bool,
    /// Whether it shows pictures above its children.
    pub has_pictures_above: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// What was painted into a window and its children. Only windows above
    /// pictures and those apart have one, as the topmost window shows all else
    /// that was painted.
    Painted(u32),
    /// The pictures of a window that are below its children.
    Pictures(u32),
    /// The pictures of a window that are above its children.
    PicturesAbove(u32),
}

/// The levels of a tree of windows, the lowest first.
#[must_use]
pub fn levels(tree: &[Leaf]) -> Vec<Level> {
    struct Open<'a> {
        leaf: &'a Leaf,
        is_over_pictures: bool,
    }
    let mut levels = Vec::new();
    let mut open: Vec<Open<'_>> = Vec::new();
    let close = |open: Open<'_>, levels: &mut Vec<Level>| {
        if open.leaf.has_pictures_above {
            levels.push(Level::PicturesAbove(open.leaf.window));
        }
    };
    for leaf in tree {
        while let Some(done) = open.pop_if(|open| open.leaf.window != leaf.within) {
            close(done, &mut levels);
        }
        let mut is_over_pictures = open.last().is_some_and(|around| around.is_over_pictures);
        if leaf.is_apart || is_over_pictures && leaf.is_painted {
            levels.push(Level::Painted(leaf.window));
            is_over_pictures = leaf.is_apart;
        }
        if leaf.has_pictures {
            levels.push(Level::Pictures(leaf.window));
            is_over_pictures = true;
        }
        open.push(Open {
            leaf,
            is_over_pictures,
        });
    }
    while let Some(done) = open.pop() {
        close(done, &mut levels);
    }
    levels
}
