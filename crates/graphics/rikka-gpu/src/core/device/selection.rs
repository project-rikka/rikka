use std::collections::HashSet;
use std::ffi::{CStr, CString};

use ash::{ext, khr, vk};
#[cfg(unix)]
use rikka_gpu_drivers::{Adapter, AdapterKind, PciAddress, Selection};

use crate::core::caps::{FeatureChain, FeatureRequest};
#[cfg(unix)]
use crate::core::dmabuf_support::{self, DmabufSupport, DrmNodeIds};
use crate::core::fault;
use crate::core::instance::VulkanInstance;
use crate::error::{Error, Result};
#[cfg(windows)]
use crate::win32;

use super::RenderDevice;
use super::request::DeviceRequest;
#[cfg(unix)]
use super::request::DrmNode;

#[cfg(windows)]
const PREFERRED_SCORE: u32 = 1000;

#[cfg(windows)]
const PRESENTS_SCORE: u32 = 10_000;

pub(crate) fn device_extensions(
    instance: &VulkanInstance,
    physical: vk::PhysicalDevice,
) -> Option<HashSet<CString>> {
    let properties = unsafe {
        instance
            .handle()
            .enumerate_device_extension_properties(physical)
    }
    .ok()?;
    Some(
        properties
            .iter()
            .filter_map(|ext| ext.extension_name_as_c_str().ok())
            .map(CStr::to_owned)
            .collect(),
    )
}

pub(super) struct Candidate {
    pub(super) physical: vk::PhysicalDevice,
    pub(super) queue_family: u32,
    pub(super) queue_count: u32,
    #[cfg(windows)]
    score: u32,
    #[cfg(unix)]
    adapter: Adapter,
    pub(super) name: String,
    #[cfg(unix)]
    pub(super) dmabuf: Option<DmabufSupport>,
    #[cfg(unix)]
    pub(super) drm_nodes: Option<DrmNodeIds>,
    #[cfg(windows)]
    pub(super) presentation: Option<win32::Presentation>,
    #[cfg(windows)]
    pub(super) luid: Option<[u8; 8]>,
    pub(super) features: FeatureChain,
    pub(super) extensions: HashSet<CString>,
    pub(super) faults: bool,
}

#[cfg(windows)]
impl Candidate {
    fn ranked_by(mut self, preferred: Option<[u8; 8]>) -> Self {
        if preferred.is_some() && self.luid == preferred {
            self.score += PREFERRED_SCORE;
        }
        if self.presentation.is_some() {
            self.score += PRESENTS_SCORE;
        }
        self
    }
}

pub(super) fn global_priority(extensions: &HashSet<CString>) -> Option<&'static CStr> {
    [khr::global_priority::NAME, ext::global_priority::NAME]
        .into_iter()
        .find(|name| extensions.contains(*name))
}

pub(super) fn supports_pageable_memory(
    instance: &VulkanInstance,
    physical: vk::PhysicalDevice,
) -> bool {
    let mut priority = vk::PhysicalDeviceMemoryPriorityFeaturesEXT::default();
    let mut pageable = vk::PhysicalDevicePageableDeviceLocalMemoryFeaturesEXT::default();
    let mut features = vk::PhysicalDeviceFeatures2::default()
        .push_next(&mut priority)
        .push_next(&mut pageable);
    unsafe {
        instance
            .handle()
            .get_physical_device_features2(physical, &mut features)
    };
    priority.memory_priority == vk::TRUE && pageable.pageable_device_local_memory == vk::TRUE
}

impl RenderDevice {
    pub(super) fn pick_physical_device(
        instance: &VulkanInstance,
        request: DeviceRequest,
    ) -> Result<Candidate> {
        let physical_devices = unsafe { instance.handle().enumerate_physical_devices()? };

        let mut usable = Vec::new();
        let mut rejections = Vec::new();
        let mut lacking_mesh = Vec::new();
        #[cfg(windows)]
        let preferred = win32::preferred_adapter();
        for physical in physical_devices {
            match Self::evaluate(instance, physical, request) {
                Ok(candidate) => {
                    #[cfg(windows)]
                    let candidate = candidate.ranked_by(preferred);
                    let missing = match request.three_d {
                        true => FeatureRequest::plain(true).missing_on(
                            instance.handle(),
                            physical,
                            &candidate.features,
                        ),
                        false => Vec::new(),
                    };
                    if !missing.is_empty() {
                        lacking_mesh.push(format!(
                            "{}: missing {}",
                            candidate.name,
                            missing.join(", ")
                        ));
                    } else {
                        usable.push(candidate);
                    }
                }
                Err(reason) => rejections.push(reason),
            }
        }

        if usable.is_empty() {
            return Err(match (lacking_mesh.is_empty(), rejections.is_empty()) {
                (false, _) => Error::Unsupported(format!(
                    "no GPU supports 3D rendering ({})",
                    lacking_mesh.join("; ")
                )),
                (true, true) => Error::NoSuitableDevice("no Vulkan devices found".to_owned()),
                (true, false) => Error::NoSuitableDevice(rejections.join("; ")),
            });
        }
        choose_among(usable, request)
    }

    #[cfg_attr(
        windows,
        expect(unused_variables, reason = "only DRM requests constrain the device")
    )]
    fn evaluate(
        instance: &VulkanInstance,
        physical: vk::PhysicalDevice,
        request: DeviceRequest,
    ) -> std::result::Result<Candidate, String> {
        let properties = unsafe { instance.handle().get_physical_device_properties(physical) };
        let name = properties
            .device_name_as_c_str()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "<unknown>".to_owned());

        if properties.api_version < vk::API_VERSION_1_3 {
            return Err(format!("{name}: Vulkan 1.3 not supported"));
        }

        let available = FeatureChain::query(instance.handle(), physical);
        let missing =
            FeatureRequest::plain(false).missing_on(instance.handle(), physical, &available);
        if !missing.is_empty() {
            return Err(format!("{name}: missing {}", missing.join(", ")));
        }

        let extensions = device_extensions(instance, physical)
            .ok_or_else(|| format!("{name}: failed to enumerate device extensions"))?;

        let queue_families = unsafe {
            instance
                .handle()
                .get_physical_device_queue_family_properties(physical)
        };
        let (queue_family, family) = queue_families
            .iter()
            .enumerate()
            .find(|(_, family)| family.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or_else(|| format!("{name}: no graphics queue"))?;

        #[cfg(unix)]
        let drm_nodes = dmabuf_support::drm_nodes(instance, physical, &extensions);
        #[cfg(unix)]
        let dmabuf = dmabuf_support::probe(instance, physical, &extensions);
        #[cfg(unix)]
        if let DrmNode::Required(requested) = request.drm_node {
            let Some(nodes) = drm_nodes else {
                return Err(format!("{name}: VK_EXT_physical_device_drm not supported"));
            };
            if !nodes.matches(requested) {
                return Err(format!("{name}: not the requested DRM device"));
            }
            if dmabuf.is_none() {
                return Err(format!("{name}: cannot import dmabufs"));
            }
        }

        #[cfg(unix)]
        let adapter = Adapter {
            vendor: properties.vendor_id,
            device: properties.device_id,
            kind: adapter_kind(properties.device_type),
            pci: pci_address(instance, physical, &extensions),
            presents: match request.drm_node {
                DrmNode::PresentedBy(node) => drm_nodes.is_some_and(|nodes| nodes.matches(node)),
                DrmNode::Any | DrmNode::Required(_) => false,
            },
        };

        Ok(Candidate {
            physical,
            queue_family: queue_family as u32,
            queue_count: family.queue_count,
            #[cfg(windows)]
            score: match properties.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 100,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 50,
                vk::PhysicalDeviceType::VIRTUAL_GPU => 25,
                _ => 10,
            },
            #[cfg(unix)]
            adapter,
            name,
            #[cfg(unix)]
            dmabuf,
            #[cfg(unix)]
            drm_nodes,
            #[cfg(windows)]
            presentation: win32::Presentation::probe(
                instance,
                physical,
                queue_family as u32,
                &extensions,
            ),
            #[cfg(windows)]
            luid: win32::adapter_luid(instance, physical),
            features: available,
            faults: fault::supported(instance, physical, &extensions),
            extensions,
        })
    }
}

#[cfg(unix)]
fn choose_among(mut usable: Vec<Candidate>, request: DeviceRequest) -> Result<Candidate> {
    let selection = match request.drm_node {
        DrmNode::Required(_) => Selection::default(),
        DrmNode::Any | DrmNode::PresentedBy(_) => Selection::from_env(),
    };
    let adapters: Vec<Adapter> = usable.iter().map(|candidate| candidate.adapter).collect();
    let chosen = rikka_gpu_drivers::choose(&adapters, &selection)
        .map_err(|refusal| Error::NoSuitableDevice(refusal.to_string()))?;
    let candidate = usable.swap_remove(chosen.index);
    tracing::info!("selected GPU: {} ({})", candidate.name, chosen.reason);
    Ok(candidate)
}

#[cfg(windows)]
fn choose_among(usable: Vec<Candidate>, _request: DeviceRequest) -> Result<Candidate> {
    let candidate = usable
        .into_iter()
        .reduce(|best, candidate| match candidate.score > best.score {
            true => candidate,
            false => best,
        })
        .ok_or_else(|| Error::NoSuitableDevice("no usable GPU".to_owned()))?;
    tracing::info!("selected GPU: {}", candidate.name);
    Ok(candidate)
}

#[cfg(unix)]
fn adapter_kind(device_type: vk::PhysicalDeviceType) -> AdapterKind {
    match device_type {
        vk::PhysicalDeviceType::DISCRETE_GPU => AdapterKind::Discrete,
        vk::PhysicalDeviceType::INTEGRATED_GPU => AdapterKind::Integrated,
        vk::PhysicalDeviceType::VIRTUAL_GPU => AdapterKind::Virtual,
        vk::PhysicalDeviceType::CPU => AdapterKind::Cpu,
        _ => AdapterKind::Other,
    }
}

#[cfg(unix)]
fn pci_address(
    instance: &VulkanInstance,
    physical: vk::PhysicalDevice,
    extensions: &HashSet<CString>,
) -> Option<PciAddress> {
    if !extensions.contains(vk::EXT_PCI_BUS_INFO_NAME) {
        return None;
    }
    let mut bus = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
    let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut bus);
    unsafe {
        instance
            .handle()
            .get_physical_device_properties2(physical, &mut properties);
    }
    Some(PciAddress {
        domain: bus.pci_domain,
        bus: bus.pci_bus,
        device: bus.pci_device,
        function: bus.pci_function,
    })
}
