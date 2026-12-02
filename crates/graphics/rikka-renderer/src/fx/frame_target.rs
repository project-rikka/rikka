use std::sync::Arc;

use ash::vk;
use rikka_colorimetry::BlendSpace;
use rikka_types::{Rect, Size, Transform};

use crate::renderer::ExternalAlpha;
use rikka_gpu::core::device::RenderDevice;
use rikka_gpu::core::frame_ctx::GpuFrameCtx;
use rikka_gpu::core::image::{ImageAccess, QueueTransfer, color_subresource_range, image_barrier};
use rikka_gpu::error::Result;

#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameTarget {
    pub image: vk::Image,
    pub view: vk::ImageView,
    pub format: vk::Format,
    pub texture: vk::Extent2D,
    pub turn: Transform,
    pub scene: Rect,
    pub underlay: Option<ExternalAlpha>,
    pub space: BlendSpace,
}

impl FrameTarget {
    pub(crate) fn texels(&self, rect: Rect) -> Rect {
        self.turn
            .map_rect(rect, Size::new(self.scene.width(), self.scene.height()))
    }

    pub(crate) fn barrier(
        &self,
        from: ImageAccess,
        to: ImageAccess,
    ) -> vk::ImageMemoryBarrier2<'static> {
        image_barrier(
            self.image,
            from,
            to,
            QueueTransfer::NONE,
            color_subresource_range(),
        )
    }

    pub(crate) fn sampled_view(&self, ctx: &mut GpuFrameCtx<'_>) -> Result<vk::ImageView> {
        if self.underlay != Some(ExternalAlpha::Opaque) {
            return Ok(self.view);
        }
        let opaque = OpaqueView::new(ctx.device, self.image, self.format)?;
        let view = opaque.view;
        ctx.retire.defer(ctx.frame_value, Box::new(opaque));
        Ok(view)
    }
}

struct OpaqueView {
    device: Arc<RenderDevice>,
    view: vk::ImageView,
}

impl OpaqueView {
    fn new(device: &Arc<RenderDevice>, image: vk::Image, format: vk::Format) -> Result<Self> {
        let mut usage = vk::ImageViewUsageCreateInfo::default().usage(vk::ImageUsageFlags::SAMPLED);
        let info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .components(vk::ComponentMapping {
                a: vk::ComponentSwizzle::ONE,
                ..vk::ComponentMapping::default()
            })
            .subresource_range(color_subresource_range())
            .push_next(&mut usage);
        let view = unsafe { device.handle().create_image_view(&info, None)? };
        device.set_object_name(view, "rikka.fx.opaque_frame");
        Ok(Self {
            device: device.clone(),
            view,
        })
    }
}

impl Drop for OpaqueView {
    fn drop(&mut self) {
        unsafe { self.device.handle().destroy_image_view(self.view, None) };
    }
}
