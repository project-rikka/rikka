use std::collections::BTreeMap;

use crate::adapter::AdapterId;
use crate::snapshot::Snapshot;

#[derive(Debug, Default)]
pub(crate) struct Discovery(BTreeMap<AdapterId, Hold>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Pending,
    Held { discovering: bool },
    Failed,
}

#[derive(Debug)]
pub(crate) enum Step {
    Begin(AdapterId),
    Confirm(AdapterId),
    End(AdapterId),
}

impl Step {
    pub(crate) fn adapter(&self) -> &AdapterId {
        match self {
            Self::Begin(adapter) | Self::Confirm(adapter) | Self::End(adapter) => adapter,
        }
    }
}

impl Discovery {
    pub(crate) fn want(&mut self, adapter: AdapterId, snapshot: &Snapshot) -> Vec<Step> {
        let hold = self.0.entry(adapter).or_insert(Hold::Pending);
        if *hold == Hold::Failed {
            *hold = Hold::Pending;
        }
        self.plan(snapshot)
    }

    pub(crate) fn release(&mut self, adapter: &AdapterId) -> Option<Step> {
        match self.0.remove(adapter) {
            Some(Hold::Held { .. }) => Some(Step::End(adapter.clone())),
            Some(Hold::Pending | Hold::Failed) | None => None,
        }
    }

    pub(crate) fn plan(&mut self, snapshot: &Snapshot) -> Vec<Step> {
        self.0
            .iter_mut()
            .filter_map(|(id, hold)| {
                let Some(adapter) = snapshot.adapter(id).filter(|adapter| adapter.powered) else {
                    *hold = Hold::Pending;
                    return None;
                };
                let discovering = adapter.discovering;
                let (next, step) = match *hold {
                    Hold::Pending => (Hold::Held { discovering }, Some(Step::Begin(id.clone()))),
                    Hold::Held { discovering: true } if !discovering => {
                        (Hold::Held { discovering }, Some(Step::Confirm(id.clone())))
                    }
                    Hold::Held { .. } => (Hold::Held { discovering }, None),
                    Hold::Failed => (Hold::Failed, None),
                };
                *hold = next;
                step
            })
            .collect()
    }

    pub(crate) fn forget_sessions(&mut self) {
        for hold in self.0.values_mut() {
            *hold = Hold::Pending;
        }
    }

    pub(crate) fn fail(&mut self, adapter: &AdapterId) {
        if let Some(hold) = self.0.get_mut(adapter) {
            *hold = Hold::Failed;
        }
    }
}
