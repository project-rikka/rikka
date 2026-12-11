use crate::anchor::Holder;
use crate::error::{Error, Result};
use crate::motion::PropMotion;

#[derive(Debug)]
pub struct Family<'a> {
    members: Vec<(&'a str, &'a PropMotion)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    Unseen,
    Open,
    Done,
}

impl<'a> Family<'a> {
    pub fn new(members: impl IntoIterator<Item = (&'a str, &'a PropMotion)>) -> Self {
        Self {
            members: members.into_iter().collect(),
        }
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.members.iter().position(|(held, _)| *held == name)
    }

    #[must_use]
    pub fn parent_at(&self, member: usize, frame: f32) -> Option<usize> {
        let (_, motion) = self.members.get(member)?;
        let parent = self.position(motion.anchor_at(frame)?.item_name()?)?;
        (parent != member).then_some(parent)
    }

    #[must_use]
    pub fn order_at(&self, frame: f32) -> Vec<usize> {
        let mut visits = vec![Visit::Unseen; self.members.len()];
        let mut order = Vec::with_capacity(self.members.len());
        for start in 0..self.members.len() {
            let mut chain = Vec::new();
            let mut at = Some(start);
            while let Some(member) = at.filter(|member| visits[*member] == Visit::Unseen) {
                visits[member] = Visit::Open;
                chain.push(member);
                at = self.parent_at(member, frame);
            }
            for member in chain.into_iter().rev() {
                visits[member] = Visit::Done;
                order.push(member);
            }
        }
        order
    }

    pub fn admits(&self, item: &str, holder: &Holder) -> Result<()> {
        let Some(parent) = holder.item_name() else {
            return Ok(());
        };
        let refusal = || Error::Cycle {
            item: item.to_owned(),
            holder: parent.to_owned(),
        };
        let mut reached = vec![parent];
        let mut at = 0;
        while let Some(name) = reached.get(at).copied() {
            if name == item {
                return Err(refusal());
            }
            if let Some(member) = self.position(name) {
                for held in self.members[member].1.item_holders() {
                    if !reached.contains(&held) {
                        reached.push(held);
                    }
                }
            }
            at += 1;
        }
        Ok(())
    }
}
