use crate::core::video_support::VideoNeed;

#[derive(Clone, Copy, Debug, Default)]
pub struct DeviceRequest {
    #[cfg(unix)]
    pub drm_node: DrmNode,
    pub three_d: bool,
    pub compute: bool,
    pub background: bool,
    pub video: VideoNeed,
    pub prioritized: bool,
    pub transfer: bool,
    pub ray_tracing: bool,
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrmNode {
    #[default]
    Any,
    PresentedBy((u32, u32)),
    Required((u32, u32)),
}
