use rikka_proton_pass::UserAccess;

const FALLBACK_COUNT: usize = 100;
const FALLBACK_CHILDREN: usize = 10;
const FALLBACK_DEPTH: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderLimits {
    pub count: usize,
    pub children: usize,
    pub depth: usize,
}

impl Default for FolderLimits {
    fn default() -> FolderLimits {
        FolderLimits {
            count: FALLBACK_COUNT,
            children: FALLBACK_CHILDREN,
            depth: FALLBACK_DEPTH,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderLimit {
    Count,
    Children,
    Depth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveBlock {
    Here,
    Inside,
    Children,
    Depth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderAccess {
    pub allowed: bool,
    pub limits: FolderLimits,
}

impl FolderAccess {
    #[must_use]
    pub fn from_access(access: &UserAccess) -> FolderAccess {
        let plan = access.plan();
        let limit = |value: Option<i64>, fallback: usize| {
            value
                .and_then(|value| usize::try_from(value).ok())
                .unwrap_or(fallback)
        };
        FolderAccess {
            allowed: plan.allows_folders(),
            limits: FolderLimits {
                count: limit(plan.folder_max_count(), FALLBACK_COUNT),
                children: limit(plan.folder_max_children(), FALLBACK_CHILDREN),
                depth: limit(plan.folder_max_depth(), FALLBACK_DEPTH),
            },
        }
    }
}
