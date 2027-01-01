use core::fmt;

/// The result every system call returns.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct NtStatus(pub u32);

impl NtStatus {
    /// Whether the call did what it was asked, with or without a remark.
    pub fn is_success(self) -> bool {
        self.0 < 0x8000_0000
    }

    /// Whether the call failed, which is more than a warning.
    pub fn is_error(self) -> bool {
        self.0 >= 0xc000_0000
    }
}

macro_rules! statuses {
    ($($name:ident = $value:literal,)*) => {
        impl NtStatus {
            $(pub const $name: Self = Self($value);)*

            /// The name of the status without its `STATUS_` prefix, when known.
            pub fn name(self) -> Option<&'static str> {
                match self.0 {
                    $($value => Some(stringify!($name)),)*
                    _ => None,
                }
            }
        }
    };
}

statuses! {
    SUCCESS = 0x0000_0000,
    ABANDONED = 0x0000_0080,
    USER_APC = 0x0000_00c0,
    ALERTED = 0x0000_0101,
    TIMEOUT = 0x0000_0102,
    PENDING = 0x0000_0103,
    REPARSE = 0x0000_0104,
    MORE_ENTRIES = 0x0000_0105,
    SOME_NOT_MAPPED = 0x0000_0107,
    DBG_REPLY_LATER = 0x4001_0001,
    OBJECT_NAME_EXISTS = 0x4000_0000,
    IMAGE_NOT_AT_BASE = 0x4000_0003,
    GUARD_PAGE_VIOLATION = 0x8000_0001,
    DATATYPE_MISALIGNMENT = 0x8000_0002,
    BREAKPOINT = 0x8000_0003,
    SINGLE_STEP = 0x8000_0004,
    BUFFER_OVERFLOW = 0x8000_0005,
    NO_MORE_FILES = 0x8000_0006,
    NO_MORE_ENTRIES = 0x8000_001a,
    WX86_SINGLE_STEP = 0x4000_001e,
    WX86_BREAKPOINT = 0x4000_001f,
    UNSUCCESSFUL = 0xc000_0001,
    NOT_IMPLEMENTED = 0xc000_0002,
    INVALID_INFO_CLASS = 0xc000_0003,
    INFO_LENGTH_MISMATCH = 0xc000_0004,
    ACCESS_VIOLATION = 0xc000_0005,
    IN_PAGE_ERROR = 0xc000_0006,
    INVALID_HANDLE = 0xc000_0008,
    HANDLE_NOT_CLOSABLE = 0xc000_0235,
    INVALID_CID = 0xc000_000b,
    PORT_ALREADY_SET = 0xc000_0048,
    PORT_NOT_SET = 0xc000_0353,
    DEBUGGER_INACTIVE = 0xc000_0354,
    PORT_MESSAGE_TOO_LONG = 0xc000_002f,
    PORT_DISCONNECTED = 0xc000_0037,
    PORT_CONNECTION_REFUSED = 0xc000_0041,
    INVALID_PORT_HANDLE = 0xc000_0042,
    REPLY_MESSAGE_MISMATCH = 0xc000_021f,
    REVISION_MISMATCH = 0xc000_0058,
    NO_SUCH_LOGON_SESSION = 0xc000_005f,
    PRIVILEGE_NOT_HELD = 0xc000_0061,
    INVALID_ACL = 0xc000_0077,
    INVALID_SECURITY_DESCR = 0xc000_0079,
    INVALID_SID = 0xc000_0078,
    BAD_IMPERSONATION_LEVEL = 0xc000_00a5,
    ILLEGAL_FUNCTION = 0xc000_00af,
    DELETE_PENDING = 0xc000_0056,
    LOCK_NOT_GRANTED = 0xc000_0055,
    OPLOCK_NOT_GRANTED = 0xc000_00e2,
    FILE_LOCK_CONFLICT = 0xc000_0054,
    RANGE_NOT_LOCKED = 0xc000_007e,
    INSTANCE_NOT_AVAILABLE = 0xc000_00ab,
    PIPE_NOT_AVAILABLE = 0xc000_00ac,
    INVALID_PIPE_STATE = 0xc000_00ad,
    PIPE_BUSY = 0xc000_00ae,
    PIPE_DISCONNECTED = 0xc000_00b0,
    PIPE_CLOSING = 0xc000_00b1,
    PIPE_CONNECTED = 0xc000_00b2,
    PIPE_LISTENING = 0xc000_00b3,
    PIPE_EMPTY = 0xc000_00d9,
    PIPE_BROKEN = 0xc000_014b,
    IO_TIMEOUT = 0xc000_00b5,
    CONNECTION_REFUSED = 0xc000_0236,
    CONNECTION_INVALID = 0xc000_023a,
    PROCESS_IS_TERMINATING = 0xc000_010a,
    PARTIAL_COPY = 0x8000_000d,
    INVALID_PARAMETER = 0xc000_000d,
    NO_SUCH_DEVICE = 0xc000_000e,
    DEVICE_NOT_CONNECTED = 0xc000_009d,
    NO_SUCH_FILE = 0xc000_000f,
    INVALID_DEVICE_REQUEST = 0xc000_0010,
    END_OF_FILE = 0xc000_0011,
    NO_MEMORY = 0xc000_0017,
    CONFLICTING_ADDRESSES = 0xc000_0018,
    NOT_MAPPED_VIEW = 0xc000_0019,
    UNABLE_TO_FREE_VM = 0xc000_001a,
    INVALID_SYSTEM_SERVICE = 0xc000_001c,
    ILLEGAL_INSTRUCTION = 0xc000_001d,
    INVALID_VIEW_SIZE = 0xc000_001f,
    INVALID_FILE_FOR_SECTION = 0xc000_0020,
    ACCESS_DENIED = 0xc000_0022,
    BUFFER_TOO_SMALL = 0xc000_0023,
    OBJECT_TYPE_MISMATCH = 0xc000_0024,
    NOT_COMMITTED = 0xc000_002d,
    OBJECT_NAME_INVALID = 0xc000_0033,
    OBJECT_NAME_NOT_FOUND = 0xc000_0034,
    OBJECT_NAME_COLLISION = 0xc000_0035,
    OBJECT_PATH_INVALID = 0xc000_0039,
    OBJECT_PATH_NOT_FOUND = 0xc000_003a,
    OBJECT_PATH_SYNTAX_BAD = 0xc000_003b,
    SECTION_TOO_BIG = 0xc000_0040,
    SHARING_VIOLATION = 0xc000_0043,
    QUOTA_EXCEEDED = 0xc000_0044,
    INVALID_PAGE_PROTECTION = 0xc000_0045,
    MUTANT_NOT_OWNED = 0xc000_0046,
    SEMAPHORE_LIMIT_EXCEEDED = 0xc000_0047,
    PROCEDURE_NOT_FOUND = 0xc000_007a,
    INVALID_IMAGE_FORMAT = 0xc000_007b,
    NO_TOKEN = 0xc000_007c,
    DISK_FULL = 0xc000_007f,
    INTEGER_DIVIDE_BY_ZERO = 0xc000_0094,
    INTEGER_OVERFLOW = 0xc000_0095,
    PRIVILEGED_INSTRUCTION = 0xc000_0096,
    INSUFFICIENT_RESOURCES = 0xc000_009a,
    MEMORY_NOT_ALLOCATED = 0xc000_00a0,
    FILE_IS_A_DIRECTORY = 0xc000_00ba,
    NOT_SUPPORTED = 0xc000_00bb,
    INVALID_USER_BUFFER = 0xc000_00e8,
    INVALID_PARAMETER_1 = 0xc000_00ef,
    INVALID_PARAMETER_2 = 0xc000_00f0,
    INVALID_PARAMETER_3 = 0xc000_00f1,
    INVALID_PARAMETER_4 = 0xc000_00f2,
    INVALID_PARAMETER_5 = 0xc000_00f3,
    STACK_OVERFLOW = 0xc000_00fd,
    DIRECTORY_NOT_EMPTY = 0xc000_0101,
    NOT_A_DIRECTORY = 0xc000_0103,
    CANCELLED = 0xc000_0120,
    COMMITMENT_LIMIT = 0xc000_012d,
    INVALID_IMAGE_NOT_MZ = 0xc000_012f,
    IMAGE_MACHINE_TYPE_MISMATCH = 0x4000_000e,
    CANNOT_DELETE = 0xc000_0121,
    SERVER_SID_MISMATCH = 0xc000_02a0,
    WMI_GUID_NOT_FOUND = 0xc000_0295,
    INVALID_IMAGE_WIN_64 = 0xc000_035a,
    INVALID_BUFFER_SIZE = 0xc000_0206,
    NOT_FOUND = 0xc000_0225,
    VARIABLE_NOT_FOUND = 0xc000_0100,
    NETWORK_UNREACHABLE = 0xc000_023c,
    STACK_BUFFER_OVERRUN = 0xc000_0409,
    INDEX_OUT_OF_BOUNDS = 0xc000_04d1,
    INVALID_MESSAGE = 0xc000_0702,
    REQUEST_CANCELED = 0xc000_0703,
    GRAPHICS_PRESENT_OCCLUDED = 0xc01e_0006,
    IORING_REQUIRED_FLAG_NOT_SUPPORTED = 0xc046_0001,
    IORING_VERSION_NOT_SUPPORTED = 0xc046_0003,
    IORING_SUBMISSION_QUEUE_TOO_BIG = 0xc046_0004,
    IORING_COMPLETION_QUEUE_TOO_BIG = 0xc046_0005,
    IORING_SUBMIT_IN_PROGRESS = 0xc046_0006,
    IORING_CORRUPT = 0xc046_0007,
    IORING_COMPLETION_QUEUE_TOO_FULL = 0xc046_0008,
}

impl fmt::Debug for NtStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => formatter.write_str(name),
            None => write!(formatter, "{:#010x}", self.0),
        }
    }
}

impl fmt::Display for NtStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, formatter)
    }
}

impl core::error::Error for NtStatus {}
