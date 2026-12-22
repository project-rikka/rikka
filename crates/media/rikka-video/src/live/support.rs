use std::ffi::{CStr, c_void};
use std::ptr;

use rikka_gpu::ash::vk::native;
use rikka_gpu::ash::{khr, vk};
use rikka_gpu::{VideoChroma, VideoDeviceHandles, VideoFormat};

use crate::live::decoder::LiveCodec;

pub(crate) fn decodes(handles: &VideoDeviceHandles, codec: LiveCodec, format: VideoFormat) -> bool {
    if format.chroma == VideoChroma::Yuv444 && !handles.features.full_chroma {
        return false;
    }
    let operations = handles
        .queue_families
        .iter()
        .fold(vk::VideoCodecOperationFlagsKHR::NONE, |all, family| {
            all | family.video_ops
        });
    match codec {
        LiveCodec::H264 if format == VideoFormat::default() => {
            let operation = vk::VideoCodecOperationFlagsKHR::DECODE_H264;
            let profile = vk::VideoDecodeH264ProfileInfoKHR::default()
                .std_profile_idc(native::StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_HIGH);
            let mut limits = vk::VideoDecodeH264CapabilitiesKHR::default();
            operations.contains(operation)
                && capable(
                    handles,
                    operation,
                    format,
                    ptr::from_ref(&profile).cast(),
                    ptr::from_mut(&mut limits).cast(),
                )
        }
        LiveCodec::Hevc => {
            let operation = vk::VideoCodecOperationFlagsKHR::DECODE_H265;
            let profile =
                vk::VideoDecodeH265ProfileInfoKHR::default().std_profile_idc(format.h265_profile());
            let mut limits = vk::VideoDecodeH265CapabilitiesKHR::default();
            operations.contains(operation)
                && capable(
                    handles,
                    operation,
                    format,
                    ptr::from_ref(&profile).cast(),
                    ptr::from_mut(&mut limits).cast(),
                )
        }
        LiveCodec::H264 | LiveCodec::Vp8 | LiveCodec::Vp9 | LiveCodec::Av1 => false,
    }
}

fn capable(
    handles: &VideoDeviceHandles,
    operation: vk::VideoCodecOperationFlagsKHR,
    format: VideoFormat,
    codec_profile: *const c_void,
    codec_limits: *mut c_void,
) -> bool {
    let load = |name: &CStr| unsafe {
        std::mem::transmute::<vk::PFN_vkVoidFunction, *const c_void>(
            handles
                .entry
                .get_instance_proc_addr(handles.instance, name.as_ptr()),
        )
    };
    let instance = khr::video_queue::InstanceFn::load(load);
    let mut profile = vk::VideoProfileInfoKHR::default()
        .video_codec_operation(operation)
        .chroma_subsampling(format.subsampling())
        .luma_bit_depth(format.component_depth())
        .chroma_bit_depth(format.component_depth());
    profile.p_next = codec_profile;
    let mut decoding = vk::VideoDecodeCapabilitiesKHR {
        p_next: codec_limits,
        ..Default::default()
    };
    let mut capabilities = vk::VideoCapabilitiesKHR {
        p_next: ptr::from_mut(&mut decoding).cast(),
        ..Default::default()
    };
    let queried = unsafe {
        (instance.get_physical_device_video_capabilities_khr)(
            handles.physical_device,
            &raw const profile,
            &raw mut capabilities,
        )
    };
    queried == vk::Result::SUCCESS
}
