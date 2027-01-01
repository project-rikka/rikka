use std::ffi::c_void;

use rikka_nt_vulkan_registry::{Handles, Objects, Width, command};
use rikka_vulkan::vk;
use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous};

struct Low {
    start: usize,
    used: usize,
}

impl Low {
    fn new() -> Self {
        const START: usize = 0x2000_0000;
        const LEN: usize = 1 << 16;
        let start = unsafe {
            mmap_anonymous(
                START as *mut c_void,
                LEN,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE | MapFlags::FIXED_NOREPLACE,
            )
        };
        Self {
            start: start.unwrap() as usize,
            used: 0,
        }
    }

    fn put(&mut self, words: &[u32]) -> u32 {
        let at = self.start + self.used;
        self.used += (words.len() * 4).next_multiple_of(8);
        for (index, word) in words.iter().enumerate() {
            unsafe { (at as *mut u32).add(index).write(*word) };
        }
        at as u32
    }
}

fn words(at: u32, count: usize) -> Vec<u32> {
    (0..count)
        .map(|index| unsafe { (at as usize as *const u32).add(index).read() })
        .collect()
}

struct Far;

const FAR: u64 = 0x7700_0000_0000;

impl Objects for Far {
    fn of_driver(&self, program: u64) -> u64 {
        if program == 0 { 0 } else { FAR + program }
    }

    fn of_program(&self, driver: u64) -> u64 {
        if driver == 0 { 0 } else { driver - FAR }
    }
}

fn call(name: &str, arguments: &[u64], function: impl FnOnce(&[u64]) -> u64) -> u64 {
    call_from(Width::Narrow, name, arguments, function)
}

fn call_from(
    width: Width,
    name: &str,
    arguments: &[u64],
    function: impl FnOnce(&[u64]) -> u64,
) -> u64 {
    let command = command(name).unwrap();
    unsafe { command.call(width, arguments, &Far, function) }
}

unsafe fn at<'a, T>(address: u64) -> &'a T {
    unsafe { &*(address as *const T) }
}

unsafe fn at_mut<'a, T>(address: u64) -> &'a mut T {
    unsafe { &mut *(address as *mut T) }
}

unsafe fn next<'a, T>(from: *const c_void) -> &'a T {
    unsafe { at(from as u64) }
}

const fn sort(of: vk::StructureType) -> u32 {
    of.as_raw() as u32
}

const LARGE: u64 = 0x1122_3344_5566_7788;
const LARGE_WORDS: [u32; 2] = [0x5566_7788, 0x1122_3344];

#[test]
fn submissions_reach_the_driver_with_their_chain_and_objects() {
    let mut low = Low::new();
    let values = low.put(&LARGE_WORDS);
    let unknown = low.put(&[0x7fff_0000, 0]);
    let timeline = low.put(&[
        sort(vk::StructureType::TIMELINE_SEMAPHORE_SUBMIT_INFO),
        unknown,
        1,
        values,
        0,
        0,
    ]);
    let after_unknown = low.put(&[0x7fff_0001, timeline]);
    let semaphores = low.put(&LARGE_WORDS);
    let stages = low.put(&[0x10]);
    let commands = low.put(&[5, 6]);
    let submits = low.put(&[
        sort(vk::StructureType::SUBMIT_INFO),
        after_unknown,
        1,
        semaphores,
        stages,
        2,
        commands,
        0,
        0,
        sort(vk::StructureType::SUBMIT_INFO),
        0,
        0,
        0,
        0,
        1,
        commands,
        1,
        semaphores,
    ]);
    let answer = call("vkQueueSubmit", &[9, 2, submits.into(), LARGE], |wide| {
        assert_eq!((wide[0], wide[1], wide[3]), (FAR + 9, 2, LARGE));
        let submits = unsafe { &*(wide[2] as *const [vk::SubmitInfo<'_>; 2]) };
        let [first, second] = submits;
        assert_eq!(first.command_buffer_count, 2);
        let commands = unsafe { *first.p_command_buffers.cast::<[vk::CommandBuffer; 2]>() };
        assert_eq!(commands.map(vk::Handle::as_raw), [FAR + 5, FAR + 6]);
        assert_eq!(first.p_wait_semaphores as u64, semaphores.into());
        assert!(first.p_signal_semaphores.is_null());
        let timeline: &vk::TimelineSemaphoreSubmitInfo<'_> = unsafe { next(first.p_next) };
        let kind = vk::StructureType::TIMELINE_SEMAPHORE_SUBMIT_INFO;
        assert_eq!(timeline.s_type, kind);
        assert!(timeline.p_next.is_null());
        assert_eq!(unsafe { *timeline.p_wait_semaphore_values }, LARGE);
        assert_eq!(second.signal_semaphore_count, 1);
        assert_eq!(unsafe { *second.p_signal_semaphores }.as_raw(), LARGE);
        0xffff_fffc
    });
    assert_eq!(answer, 0xffff_fffc);
}

#[test]
fn programs_of_64_bits_have_handles_of_their_own() {
    let semaphores = [LARGE];
    let commands = [5_u64, 6];
    let mut timeline = vk::TimelineSemaphoreSubmitInfo::default().wait_semaphore_values(&[LARGE]);
    let submit = vk::SubmitInfo {
        command_buffer_count: 2,
        p_command_buffers: commands.as_ptr().cast(),
        signal_semaphore_count: 1,
        p_signal_semaphores: semaphores.as_ptr().cast(),
        ..vk::SubmitInfo::default()
    };
    let submit = submit.push_next(&mut timeline);
    let arguments = [9, 1, &raw const submit as u64, LARGE];
    call_from(Width::Wide, "vkQueueSubmit", &arguments, |given| {
        assert_eq!((given[0], given[1], given[3]), (FAR + 9, 1, LARGE));
        let submit = unsafe { at::<vk::SubmitInfo<'_>>(given[2]) };
        let commands = unsafe { *submit.p_command_buffers.cast::<[u64; 2]>() };
        assert_eq!(commands, [FAR + 5, FAR + 6]);
        assert_eq!(unsafe { *submit.p_signal_semaphores }.as_raw(), LARGE);
        let timeline: &vk::TimelineSemaphoreSubmitInfo<'_> = unsafe { next(submit.p_next) };
        assert_eq!(unsafe { *timeline.p_wait_semaphore_values }, LARGE);
        0
    });

    let mut made = [0_u64; 3];
    let mut count = 3_u32;
    let arguments = [1, &raw mut count as u64, made.as_mut_ptr() as u64];
    call_from(
        Width::Wide,
        "vkEnumeratePhysicalDevices",
        &arguments,
        |given| {
            let to = unsafe { at_mut::<[u64; 3]>(given[2]) };
            to[..2].copy_from_slice(&[FAR + 3, FAR + 4]);
            *unsafe { at_mut::<u32>(given[1]) } = 2;
            0
        },
    );
    assert_eq!((count, made), (2, [3, 4, 0]));
}

#[test]
fn commands_tell_where_they_have_handles() {
    let cases = [
        ("vkEnumerateInstanceVersion", Handles::None),
        ("vkCmdDraw", Handles::First),
        ("vkQueuePresentKHR", Handles::First),
        ("vkGetDeviceProcAddr", Handles::First),
        ("vkCreateInstance", Handles::Within),
        ("vkEnumeratePhysicalDeviceGroups", Handles::Within),
        ("vkGetDeviceQueue2", Handles::Within),
        ("vkAllocateCommandBuffers", Handles::Within),
        ("vkFreeCommandBuffers", Handles::Within),
        ("vkCmdExecuteCommands", Handles::Within),
        ("vkQueueSubmit2", Handles::Within),
    ];
    for (name, handles) in cases {
        assert_eq!(command(name).unwrap().handles(), handles, "{name}");
    }
}

#[test]
fn lists_come_back_no_longer_than_the_driver_says() {
    const UNTOUCHED: u32 = 0xeeee_eeee;
    let mut low = Low::new();
    let count = low.put(&[4]);
    let devices = low.put(&[UNTOUCHED; 4]);
    let arguments = [1, count.into(), devices.into()];
    call("vkEnumeratePhysicalDevices", &arguments, |wide| {
        let to = unsafe { at_mut::<[u64; 4]>(wide[2]) };
        assert_eq!(*to, [0; 4]);
        to[..2].copy_from_slice(&[FAR + 3, FAR + 4]);
        *unsafe { at_mut::<u32>(wide[1]) } = 2;
        0
    });
    assert_eq!(words(count, 1), [2]);
    assert_eq!(words(devices, 4), [3, 4, UNTOUCHED, UNTOUCHED]);
    let arguments = [1, count.into(), 0];
    call("vkEnumeratePhysicalDevices", &arguments, |wide| {
        assert_eq!(wide[2], 0);
        0
    });
}

#[test]
fn a_structure_says_how_many_objects_are_made() {
    let mut low = Low::new();
    let information = low.put(&[
        sort(vk::StructureType::COMMAND_BUFFER_ALLOCATE_INFO),
        0,
        LARGE_WORDS[0],
        LARGE_WORDS[1],
        0,
        2,
    ]);
    let made = low.put(&[0; 2]);
    let arguments = [1, information.into(), made.into()];
    call("vkAllocateCommandBuffers", &arguments, |wide| {
        let information = unsafe { at::<vk::CommandBufferAllocateInfo<'_>>(wide[1]) };
        assert_eq!(information.command_pool.as_raw(), LARGE);
        assert_eq!(information.command_buffer_count, 2);
        *unsafe { at_mut::<[u64; 2]>(wide[2]) } = [FAR + 7, FAR + 8];
        0
    });
    assert_eq!(words(made, 2), [7, 8]);
}

#[test]
fn answers_come_back_through_chains_with_sizes_made_shorter() {
    let narrow = rikka_nt_vulkan_registry::layouts(rikka_nt_vulkan_registry::Width::Narrow);
    let limits = narrow
        .filter(|(name, _)| *name == "VkPhysicalDeviceProperties2")
        .map(|(_, layout)| layout.len)
        .next();
    let mut low = Low::new();
    let subgroups = low.put(&[
        sort(vk::StructureType::PHYSICAL_DEVICE_SUBGROUP_PROPERTIES),
        0,
        0,
        0,
        0,
        0,
    ]);
    let mut properties = vec![0; limits.unwrap() / 4];
    properties[0] = sort(vk::StructureType::PHYSICAL_DEVICE_PROPERTIES_2);
    properties[1] = subgroups;
    let len = properties.len();
    let properties = low.put(&properties);
    let arguments = [1, properties.into()];
    call("vkGetPhysicalDeviceProperties2", &arguments, |wide| {
        let properties = unsafe { at_mut::<vk::PhysicalDeviceProperties2<'_>>(wide[1]) };
        properties.properties.vendor_id = 0x10de;
        properties.properties.limits.min_memory_map_alignment = 64;
        properties.properties.limits.non_coherent_atom_size = LARGE;
        let subgroups = properties.p_next as u64;
        unsafe { at_mut::<vk::PhysicalDeviceSubgroupProperties<'_>>(subgroups) }.subgroup_size = 32;
        0
    });
    let found = words(properties, len);
    assert_eq!(found[1], subgroups);
    assert_eq!(found[4], 0x10de);
    assert!(found.contains(&64));
    assert!(found.windows(2).any(|pair| pair == LARGE_WORDS));
    assert_eq!(words(subgroups, 3)[2], 32);
}

#[test]
fn unions_are_what_their_selector_says() {
    let mut low = Low::new();
    let kind = sort(vk::StructureType::RESOURCE_DESCRIPTOR_INFO_EXT);
    let uniform = vk::DescriptorType::UNIFORM_BUFFER.as_raw() as u32;
    let texel = vk::DescriptorType::UNIFORM_TEXEL_BUFFER.as_raw() as u32;
    let range = low.put(&[LARGE_WORDS[0], LARGE_WORDS[1], 256, 0]);
    let texels = low.put(&[
        sort(vk::StructureType::TEXEL_BUFFER_DESCRIPTOR_INFO_EXT),
        0,
        37,
        0,
        LARGE_WORDS[0],
        LARGE_WORDS[1],
        512,
        0,
    ]);
    let to = low.put(&[range, 16]);
    let buffer = low.put(&[kind, 0, uniform, range]);
    let texel_buffer = low.put(&[kind, 0, texel, texels]);
    let write = "vkWriteResourceDescriptorsEXT";
    call(write, &[1, 1, buffer.into(), to.into()], |wide| {
        let asked = unsafe { at::<vk::ResourceDescriptorInfoEXT<'_>>(wide[2]) };
        let range = unsafe { &*asked.data.p_address_range };
        assert_eq!((range.address, range.size), (LARGE, 256));
        0
    });
    call(write, &[1, 1, texel_buffer.into(), to.into()], |wide| {
        let asked = unsafe { at::<vk::ResourceDescriptorInfoEXT<'_>>(wide[2]) };
        let texels = unsafe { &*asked.data.p_texel_buffer };
        assert_eq!(texels.format.as_raw(), 37);
        let range = texels.address_range;
        assert_eq!((range.address, range.size), (LARGE, 512));
        0
    });
}

#[test]
fn addresses_of_addresses_and_memory_routines_are_seen_to() {
    let mut low = Low::new();
    let name = low.put(&[u32::from_le_bytes(*b"abc\0")]);
    let names = low.put(&[name, name]);
    let information = low.put(&[
        sort(vk::StructureType::INSTANCE_CREATE_INFO),
        0,
        0,
        0,
        0,
        0,
        2,
        names,
    ]);
    let instance = low.put(&[0]);
    let arguments = [information.into(), 0xdead, instance.into()];
    call("vkCreateInstance", &arguments, |wide| {
        assert_eq!(wide[1], 0);
        let information = unsafe { at::<vk::InstanceCreateInfo<'_>>(wide[0]) };
        assert_eq!(information.enabled_extension_count, 2);
        for index in 0..2 {
            let given = unsafe { information.pp_enabled_extension_names.add(index).read() };
            assert_eq!(given as u64, name.into());
        }
        *unsafe { at_mut::<u64>(wide[2]) } = FAR + 21;
        0
    });
    assert_eq!(words(instance, 1), [21]);
}

#[test]
fn numbers_of_64_bits_are_known_among_the_parameters() {
    for (name, longs) in [
        ("vkCmdDraw", 0),
        ("vkCmdWriteTimestamp2", 0b110),
        ("vkMapMemory", 0b1110),
        ("vkWaitForFences", 0b1_0000),
        ("vkCmdFillBuffer", 0b1110),
    ] {
        assert_eq!(command(name).unwrap().longs(), longs, "{name}");
    }
    assert_eq!(command("vkCmdSetDepthBias").unwrap().floats, 0b1110);
    assert_eq!(command("vkCreateFence").unwrap().ignored(), 0b100);
}

#[test]
fn a_pointer_of_the_driver_comes_back_in_the_room_of_one_of_the_program() {
    const UNTOUCHED: u32 = 0xeeee_eeee;
    let mut low = Low::new();
    let handle = low.put(&[0, UNTOUCHED]);
    call("vkGetDeviceInternalHandleNV", &[1, handle.into()], |wide| {
        *unsafe { at_mut::<u64>(wide[1]) } = 0x1234_5678;
        0
    });
    assert_eq!(words(handle, 2), [0x1234_5678, UNTOUCHED]);
}
