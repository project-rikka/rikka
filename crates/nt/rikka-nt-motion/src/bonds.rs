use std::collections::VecDeque;

/// Everything that two can share.
const ALL: u32 = u32::MAX;

#[derive(Debug)]
struct Bond<Key> {
    ends: [Key; 2],
    parts: u32,
}

impl<Key: Copy + PartialEq> Bond<Key> {
    fn other_end(&self, key: Key) -> Option<Key> {
        match self.ends {
            [one, other] if one == key => Some(other),
            [other, one] if one == key => Some(other),
            _ => None,
        }
    }
}

/// Which trackers move along with which others, and in what parts.
#[derive(Debug)]
pub struct Bonds<Key>(Vec<Bond<Key>>);

impl<Key> Default for Bonds<Key> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<Key: Copy + PartialEq> Bonds<Key> {
    /// Lets two share the parts whose bits are set from now on, or nothing at
    /// all when none is.
    pub fn bind(&mut self, one: Key, other: Key, parts: u32) {
        self.0.retain(|bond| bond.other_end(one) != Some(other));
        if parts != 0 && one != other {
            self.0.push(Bond {
                ends: [one, other],
                parts,
            });
        }
    }

    pub fn forget(&mut self, key: Key) {
        self.0.retain(|bond| bond.other_end(key).is_none());
    }

    pub fn holds(&self, key: Key) -> bool {
        self.0.iter().any(|bond| bond.other_end(key).is_some())
    }

    /// The others that move when one does, nearest first, and the parts that
    /// reach each of them.
    pub fn led_by(&self, leader: Key) -> Vec<(Key, u32)> {
        let mut led: Vec<(Key, u32)> = Vec::new();
        let mut open = VecDeque::from([(leader, ALL)]);
        while let Some((key, parts)) = open.pop_front() {
            for bond in &self.0 {
                let Some(end) = bond.other_end(key) else {
                    continue;
                };
                let known =
                    { led.iter().find(|(known, _)| *known == end) }.map(|(_, parts)| *parts);
                let fresh = parts & bond.parts & !known.unwrap_or(0);
                if fresh == 0 || end == leader {
                    continue;
                }
                match led.iter_mut().find(|(known, _)| *known == end) {
                    Some((_, parts)) => *parts |= fresh,
                    None => led.push((end, fresh)),
                }
                open.push_back((end, fresh));
            }
        }
        led
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}
