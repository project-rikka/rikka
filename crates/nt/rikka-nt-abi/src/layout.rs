//! Offsets of the fields the kernel fills in structures user mode owns.

/// `TEB`.
pub mod teb {
    pub const LEN: usize = 0x1878;
    pub const EXCEPTION_LIST: usize = 0x00;
    pub const STACK_BASE: usize = 0x08;
    pub const STACK_LIMIT: usize = 0x10;
    pub const ARBITRARY_USER_POINTER: usize = 0x28;
    pub const SELF: usize = 0x30;
    pub const CLIENT_ID: usize = 0x40;
    pub const THREAD_LOCAL_STORAGE: usize = 0x58;
    pub const PEB: usize = 0x60;
    pub const LAST_ERROR: usize = 0x68;
    pub const WIN32_THREAD: usize = 0x78;
    pub const EXCEPTION_CODE: usize = 0x2c0;
    pub const REAL_CLIENT_ID: usize = 0x7d8;
    pub const WIN32_CLIENT: usize = 0x800;
    /// The device context calls are being collected for.
    pub const BATCH_OFFSET: usize = 0x2f0;
    pub const BATCH_DEVICE_CONTEXT: usize = 0x2f8;
    pub const STATIC_UNICODE_STRING: usize = 0x1258;
    pub const STATIC_UNICODE_BUFFER: usize = 0x1268;
    pub const STATIC_UNICODE_BUFFER_LEN: u16 = 522;
    pub const DEALLOCATION_STACK: usize = 0x1478;
    pub const TLS_SLOTS: usize = 0x1480;
    pub const TLS_SLOT_COUNT: u32 = 64;
    pub const GUARANTEED_STACK_BYTES: usize = 0x1748;
    pub const TLS_EXPANSION: usize = 0x1780;
    pub const IS_IMPERSONATING: usize = 0x179c;
    pub const SAME_TEB_FLAGS: usize = 0x17ee;
    pub const INITIAL_THREAD: u16 = 1 << 10;
    /// How far from here the block for code of 32 bits is.
    pub const NARROW_OFFSET: usize = 0x180c;
}

/// `TEB` of 32 bits.
pub mod narrow_teb {
    pub const EXCEPTION_LIST: usize = 0x00;
    pub const STACK_BASE: usize = 0x04;
    pub const STACK_LIMIT: usize = 0x08;
    pub const SELF: usize = 0x18;
    pub const CLIENT_ID: usize = 0x20;
    pub const THREAD_LOCAL_STORAGE: usize = 0x2c;
    pub const PEB: usize = 0x30;
    pub const LAST_ERROR: usize = 0x34;
    pub const BATCH_OFFSET: usize = 0x1d4;
    pub const BATCH_DEVICE_CONTEXT: usize = 0x1d8;
    pub const REAL_CLIENT_ID: usize = 0x6b4;
    pub const STATIC_UNICODE_STRING: usize = 0xbf8;
    pub const STATIC_UNICODE_BUFFER: usize = 0xc00;
    pub const DEALLOCATION_STACK: usize = 0xe0c;
    pub const TLS_SLOTS: usize = 0xe10;
    pub const TLS_EXPANSION: usize = 0xf94;
    pub const SAME_TEB_FLAGS: usize = 0xfca;
    pub const IS_IMPERSONATING: usize = 0xf9c;
    /// Where the block of 64 bits is.
    pub const WIDE_TEB: usize = 0xf70;
    pub const WIDE_OFFSET: usize = 0xfdc;
}

/// `PEB`.
pub mod peb {
    pub const LEN: usize = 0x7d8;
    pub const BEING_DEBUGGED: usize = 0x02;
    pub const BIT_FIELD: usize = 0x03;
    pub const PROTECTED: u8 = 1 << 1;
    pub const DYNAMICALLY_RELOCATED: u8 = 1 << 2;
    pub const PACKAGED: u8 = 1 << 4;
    pub const CONTAINED: u8 = 1 << 5;
    pub const PROTECTED_LIGHT: u8 = 1 << 6;
    pub const LONG_PATH_AWARE: u8 = 1 << 7;
    pub const MUTANT: usize = 0x08;
    pub const IMAGE_BASE: usize = 0x10;
    pub const PROCESS_PARAMETERS: usize = 0x20;
    pub const PROCESS_HEAP: usize = 0x30;
    pub const KERNEL_CALLBACKS: usize = 0x58;
    pub const API_SET_MAP: usize = 0x68;
    pub const READ_ONLY_SHARED_MEMORY: usize = 0x88;
    pub const READ_ONLY_STATIC_SERVER_DATA: usize = 0x98;
    pub const ANSI_CODE_PAGE_DATA: usize = 0xa0;
    pub const OEM_CODE_PAGE_DATA: usize = 0xa8;
    pub const CASE_TABLE_DATA: usize = 0xb0;
    pub const PROCESSOR_COUNT: usize = 0xb8;
    pub const CRITICAL_SECTION_TIMEOUT: usize = 0xc0;
    pub const HEAP_SEGMENT_RESERVE: usize = 0xc8;
    pub const HEAP_SEGMENT_COMMIT: usize = 0xd0;
    pub const HEAP_DECOMMIT_TOTAL_FREE: usize = 0xd8;
    pub const HEAP_DECOMMIT_FREE_BLOCK: usize = 0xe0;
    pub const HEAP_MAXIMUM_COUNT: usize = 0xec;
    pub const HEAP_LIST: usize = 0xf0;
    pub const GDI_HANDLES: usize = 0xf8;
    pub const OS_MAJOR_VERSION: usize = 0x118;
    pub const OS_MINOR_VERSION: usize = 0x11c;
    pub const OS_BUILD: usize = 0x120;
    pub const OS_PLATFORM: usize = 0x124;
    pub const SUBSYSTEM: usize = 0x128;
    pub const SUBSYSTEM_MAJOR_VERSION: usize = 0x12c;
    pub const SUBSYSTEM_MINOR_VERSION: usize = 0x130;
    pub const ACTIVE_AFFINITY: usize = 0x138;
    pub const SESSION_ID: usize = 0x2c0;
    pub const SHIMS: usize = 0x2d8;
    pub const ACTIVATION_CONTEXT: usize = 0x2f8;
    pub const DEFAULT_ACTIVATION_CONTEXT: usize = 0x308;
    pub const MINIMUM_STACK_COMMIT: usize = 0x318;
    pub const ACTIVE_CODE_PAGE: usize = 0x34c;
    pub const OEM_CODE_PAGE: usize = 0x34e;
    pub const USE_CASE_MAPPING: usize = 0x350;
    pub const CSR_SHARED_MEMORY: usize = 0x380;
    pub const LEAP_SECOND_DATA: usize = 0x7b8;
}

/// `PEB` of 32 bits.
pub mod narrow_peb {
    pub const LEN: usize = 0x490;
    pub const BIT_FIELD: usize = 0x03;
    pub const MUTANT: usize = 0x04;
    pub const IMAGE_BASE: usize = 0x08;
    pub const PROCESS_PARAMETERS: usize = 0x10;
    pub const API_SET_MAP: usize = 0x38;
    pub const ANSI_CODE_PAGE_DATA: usize = 0x58;
    pub const OEM_CODE_PAGE_DATA: usize = 0x5c;
    pub const CASE_TABLE_DATA: usize = 0x60;
    pub const PROCESSOR_COUNT: usize = 0x64;
    pub const CRITICAL_SECTION_TIMEOUT: usize = 0x70;
    pub const HEAP_SEGMENT_RESERVE: usize = 0x78;
    pub const HEAP_SEGMENT_COMMIT: usize = 0x7c;
    pub const HEAP_DECOMMIT_TOTAL_FREE: usize = 0x80;
    pub const HEAP_DECOMMIT_FREE_BLOCK: usize = 0x84;
    pub const HEAP_MAXIMUM_COUNT: usize = 0x8c;
    pub const HEAP_LIST: usize = 0x90;
    pub const OS_MAJOR_VERSION: usize = 0xa4;
    pub const OS_MINOR_VERSION: usize = 0xa8;
    pub const OS_BUILD: usize = 0xac;
    pub const OS_PLATFORM: usize = 0xb0;
    pub const SUBSYSTEM: usize = 0xb4;
    pub const SUBSYSTEM_MAJOR_VERSION: usize = 0xb8;
    pub const SUBSYSTEM_MINOR_VERSION: usize = 0xbc;
    pub const ACTIVE_AFFINITY: usize = 0xc0;
    pub const SESSION_ID: usize = 0x1d4;
    pub const SHIMS: usize = 0x1e8;
    pub const MINIMUM_STACK_COMMIT: usize = 0x208;
    pub const ACTIVE_CODE_PAGE: usize = 0x228;
    pub const OEM_CODE_PAGE: usize = 0x22a;
}

/// `RTL_USER_PROCESS_PARAMETERS` of 32 bits.
pub mod narrow_parameters {
    pub const LEN: usize = 0x2d0;
    pub const MAXIMUM_LENGTH: usize = 0x00;
    pub const LENGTH: usize = 0x04;
    pub const FLAGS: usize = 0x08;
    pub const CONSOLE_HANDLE: usize = 0x10;
    pub const CONSOLE_FLAGS: usize = 0x14;
    pub const STANDARD_INPUT: usize = 0x18;
    pub const STANDARD_OUTPUT: usize = 0x1c;
    pub const STANDARD_ERROR: usize = 0x20;
    pub const CURRENT_DIRECTORY: usize = 0x24;
    pub const DLL_PATH: usize = 0x30;
    pub const IMAGE_PATH: usize = 0x38;
    pub const COMMAND_LINE: usize = 0x40;
    pub const ENVIRONMENT: usize = 0x48;
    /// The nine numbers about the first window.
    pub const WINDOW: usize = 0x4c;
    pub const WINDOW_TITLE: usize = 0x70;
    pub const DESKTOP: usize = 0x78;
    pub const SHELL: usize = 0x80;
    pub const RUNTIME_DATA: usize = 0x88;
    pub const ENVIRONMENT_SIZE: usize = 0x290;
    pub const PROCESS_GROUP_ID: usize = 0x29c;
    pub const LOADER_THREADS: usize = 0x2a0;
}

/// `PS_SYSTEM_DLL_INIT_BLOCK`, which `ntdll.dll` exports.
pub mod loader_block {
    pub const SIZE: usize = 0x00;
    /// `Wow64SharedInformation`: addresses in `ntdll.dll` of 32 bits.
    pub const NARROW_ROUTINES: usize = 0x18;
}

/// `RTL_USER_PROCESS_PARAMETERS`.
pub mod parameters {
    pub const LEN: usize = 0x450;
    pub const NORMALIZED: u32 = 1;
    pub const MAXIMUM_LENGTH: usize = 0x00;
    pub const LENGTH: usize = 0x04;
    pub const FLAGS: usize = 0x08;
    pub const CONSOLE_HANDLE: usize = 0x10;
    pub const CONSOLE_FLAGS: usize = 0x18;
    pub const STANDARD_INPUT: usize = 0x20;
    pub const STANDARD_OUTPUT: usize = 0x28;
    pub const STANDARD_ERROR: usize = 0x30;
    pub const CURRENT_DIRECTORY: usize = 0x38;
    pub const DLL_PATH: usize = 0x50;
    pub const IMAGE_PATH: usize = 0x60;
    pub const COMMAND_LINE: usize = 0x70;
    pub const ENVIRONMENT: usize = 0x80;
    /// The nine numbers about the first window.
    pub const WINDOW: usize = 0x88;
    pub const WINDOW_FLAGS: usize = 0xa4;
    pub const WINDOW_TITLE: usize = 0xb0;
    pub const DESKTOP: usize = 0xc0;
    pub const SHELL: usize = 0xd0;
    pub const RUNTIME_DATA: usize = 0xe0;
    pub const ENVIRONMENT_SIZE: usize = 0x3f0;
    pub const PROCESS_GROUP_ID: usize = 0x408;
    pub const LOADER_THREADS: usize = 0x40c;
}

/// `KUSER_SHARED_DATA`, at a fixed address in every process.
pub mod shared {
    pub const ADDRESS: usize = 0x7ffe_0000;
    pub const TICK_COUNT_MULTIPLIER: usize = 0x04;
    pub const INTERRUPT_TIME: usize = 0x08;
    pub const SYSTEM_TIME: usize = 0x14;
    pub const TIME_ZONE_BIAS: usize = 0x20;
    pub const TIME_ZONE_ID: usize = 0x240;
    pub const IMAGE_NUMBER_LOW: usize = 0x2c;
    pub const IMAGE_NUMBER_HIGH: usize = 0x2e;
    pub const SYSTEM_ROOT: usize = 0x30;
    pub const LARGE_PAGE_MINIMUM: usize = 0x244;
    pub const BUILD_NUMBER: usize = 0x260;
    pub const PRODUCT_TYPE: usize = 0x264;
    pub const PRODUCT_TYPE_IS_VALID: usize = 0x268;
    pub const NATIVE_ARCHITECTURE: usize = 0x26a;
    pub const MAJOR_VERSION: usize = 0x26c;
    pub const MINOR_VERSION: usize = 0x270;
    pub const PROCESSOR_FEATURES: usize = 0x274;
    pub const BOOT_ID: usize = 0x2c4;
    pub const SUITE_MASK: usize = 0x2d0;
    pub const MITIGATION_POLICIES: usize = 0x2d5;
    pub const CYCLES_PER_YIELD: usize = 0x2d6;
    pub const ACTIVE_CONSOLE: usize = 0x2d8;
    pub const FEATURE_CHANGE_STAMP: usize = 0x720;
    pub const PHYSICAL_PAGES: usize = 0x2e8;
    pub const SHARED_DATA_FLAGS: usize = 0x2f0;
    pub const QPC_FREQUENCY: usize = 0x300;
    pub const SYSTEM_CALL: usize = 0x308;
    pub const FULL_PHYSICAL_PAGES: usize = 0x310;
    pub const TICK_COUNT: usize = 0x320;
    pub const COOKIE: usize = 0x330;
    /// Odd while the times and what the counter showed at them change.
    pub const TIME_LOCK: usize = 0x340;
    pub const SYSTEM_TIME_COUNTER: usize = 0x348;
    pub const INTERRUPT_TIME_COUNTER: usize = 0x350;
    pub const SYSTEM_TIME_STEP: usize = 0x358;
    pub const INTERRUPT_TIME_STEP: usize = 0x360;
    pub const SYSTEM_TIME_SHIFT: usize = 0x368;
    pub const INTERRUPT_TIME_SHIFT: usize = 0x369;
    pub const UNPARKED_PROCESSORS: usize = 0x36a;
    pub const ACTIVE_PROCESSORS: usize = 0x3c0;
    pub const ACTIVE_GROUPS: usize = 0x3c4;
    pub const QPC_BYPASS: usize = 0x3c6;
    pub const XSTATE: usize = 0x3d8;
}
