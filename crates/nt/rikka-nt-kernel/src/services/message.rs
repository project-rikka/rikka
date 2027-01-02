use std::sync::Arc;

use rikka_nt_abi::{ClientId, Handle, NtStatus};

use super::fields::Fields;
use crate::cpu::User;
use crate::narrow::Width;
use crate::ports::{Attached, Delivery, Kind, Message, Parcel, Role, Side};
use crate::process::Process;
use crate::security::Token;

const CONTINUATION_REQUIRED: u16 = 0x2000;
const FROM_KERNEL: u16 = 0x8000;
const HEADER_LEN: usize = 0x28;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Header {
    data_len: u16,
    total_len: u16,
    kind: u16,
    pub(super) data_offset: u16,
    pub(super) client: ClientId,
    pub(super) id: u32,
}

impl Header {
    fn is(&self, kind: Kind) -> bool {
        const KIND: u16 = 0xff;
        self.kind & KIND == kind as u16
    }

    pub(super) fn is_datagram(&self) -> bool {
        self.is(Kind::Datagram)
    }

    pub(super) fn is_request(&self) -> bool {
        self.is(Kind::Request)
    }

    pub(super) fn known_id(&self) -> Option<u32> {
        const RESERVED: u32 = 0x8000_0000;
        (self.id != 0 && self.id & RESERVED == 0).then_some(self.id)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct MessageAt {
    at: u64,
    header: Width,
    pub(super) width: Width,
}

impl MessageAt {
    const IS_NARROW: u32 = 1 << 31;
    const HAS_WIDE_HEADER: u32 = 1 << 30;

    pub(super) fn new(message: User<u8>, flags: u32) -> Self {
        let width = if flags & Self::IS_NARROW != 0 {
            Width::Narrow
        } else {
            Width::Wide
        };
        Self {
            at: message.address(),
            header: if flags & Self::HAS_WIDE_HEADER != 0 {
                Width::Wide
            } else {
                width
            },
            width,
        }
    }

    pub(super) fn classic(message: User<u8>) -> Self {
        let width = Width::of_process();
        Self {
            at: message.address(),
            header: width,
            width,
        }
    }

    pub(super) fn widened(message: User<u8>) -> Self {
        Self {
            header: Width::Wide,
            ..Self::classic(message)
        }
    }

    pub(super) fn known(message: User<u8>) -> Result<Self, NtStatus> {
        const THREAD_AT: usize = 0xc;
        let thread = message.byte_offset(THREAD_AT).cast::<u32>().read()?;
        let header = if thread == 0 {
            Width::Wide
        } else {
            Width::Narrow
        };
        Ok(Self {
            at: message.address(),
            header,
            width: Width::of_process(),
        })
    }

    pub(super) fn given(self) -> Option<Self> {
        (self.at != 0).then_some(self)
    }

    const CLIENT_AT: u64 = 8;

    fn header_len(self) -> usize {
        match self.header {
            Width::Narrow => 0x18,
            Width::Wide => HEADER_LEN,
        }
    }

    fn id_at(self) -> u64 {
        self.header.slot(self.at + Self::CLIENT_AT, 2)
    }

    pub(super) fn read(self) -> Result<Header, NtStatus> {
        let [data_len, total_len, kind, data_offset] = User::new(self.at).read()?;
        let client = self.at + Self::CLIENT_AT;
        Ok(Header {
            data_len,
            total_len,
            kind,
            data_offset,
            client: ClientId {
                process: self.header.read(client)?,
                thread: self.header.read(self.header.slot(client, 1))?,
            },
            id: User::new(self.id_at()).read()?,
        })
    }

    pub(super) fn read_data(self, header: &Header) -> Result<Vec<u8>, NtStatus> {
        if usize::from(header.total_len) < usize::from(header.data_len) + self.header_len() {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        self.data().read_all(header.data_len.into())
    }

    fn data(self) -> User<u8> {
        User::new(self.at + self.header_len() as u64)
    }

    fn write(self, header: &Header, data: &[u8]) -> Result<(), NtStatus> {
        let lens = [
            header.data_len,
            header.total_len,
            header.kind,
            header.data_offset,
        ];
        User::new(self.at).write(lens)?;
        let client = self.at + Self::CLIENT_AT;
        self.header.write(client, header.client.process)?;
        self.header
            .write(self.header.slot(client, 1), header.client.thread)?;
        User::new(self.id_at()).write(u64::from(header.id))?;
        if self.header == Width::Wide {
            User::new(self.id_at() + 8).write(0u64)?;
        }
        self.data().write_all(data)
    }

    pub(super) fn total_from_kernel(self, len: usize) -> usize {
        (len + self.header_len()).saturating_sub(HEADER_LEN)
    }

    pub(super) fn total_to_kernel(self, len: usize) -> usize {
        len + HEADER_LEN - self.header_len()
    }

    pub(super) fn tell_number(
        self,
        message: &Message,
        attributes: User<u8>,
    ) -> Result<(), NtStatus> {
        User::new(self.id_at()).write(message.id)?;
        if let Some((attributes, _)) = Attributes::new(attributes, self.width)?
            && let Some(at) = attributes.field(attribute::CONTEXT)
        {
            User::<u32>::new(self.width.slot(at, 2))
                .at(1)
                .write(message.id)?;
        }
        Ok(())
    }
}

pub(super) fn number_in_context(context: User<u8>) -> Result<u32, NtStatus> {
    let numbers = Width::of_process().slot(context.address(), 2);
    User::<u32>::new(numbers).at(1).read()
}

#[derive(Clone, Copy, Debug)]
struct Attributes {
    at: User<u8>,
    allocated: u32,
    width: Width,
}

mod attribute {
    pub(super) const VIEW: u32 = 0x4000_0000;
    pub(super) const CONTEXT: u32 = 0x2000_0000;
    pub(super) const HANDLE: u32 = 0x1000_0000;
    pub(super) const TOKEN: u32 = 0x0800_0000;
    pub(super) const ALL: [(u32, usize, usize); 7] = [
        (0x8000_0000, 0x18, 0x0c),
        (VIEW, 0x20, 0x10),
        (CONTEXT, 0x20, 0x14),
        (HANDLE, 0x18, 0x10),
        (TOKEN, 0x18, 0x18),
        (0x0400_0000, 8, 4),
        (0x0200_0000, 8, 8),
    ];
}

const UNMAPS_EXISTING: u32 = 0x1_0000;
const SAME_ACCESS: u32 = 0x1_0000;
const IS_INDIRECT: u32 = 0x4_0000;
const TAKES_MANY_HANDLES: u32 = 0x200_0000;

impl Attributes {
    fn new(at: User<u8>, width: Width) -> Result<Option<(Self, u32)>, NtStatus> {
        let Some(at) = at.given() else {
            return Ok(None);
        };
        let [allocated, valid] = at.cast::<[u32; 2]>().read()?;
        let attributes = Self {
            at,
            allocated,
            width,
        };
        Ok(Some((attributes, valid)))
    }

    fn field(&self, wanted: u32) -> Option<u64> {
        const HEADER_LEN: usize = 8;
        let before = attribute::ALL
            .iter()
            .take_while(|(flag, ..)| *flag != wanted)
            .filter(|(flag, ..)| self.allocated & flag != 0)
            .map(|(_, wide, narrow)| match self.width {
                Width::Wide => wide,
                Width::Narrow => narrow,
            })
            .sum::<usize>();
        let at = self.at.address() + (HEADER_LEN + before) as u64;
        (self.allocated & wanted != 0).then_some(at)
    }

    fn set_valid(&self, valid: u32) -> Result<(), NtStatus> {
        self.at.byte_offset(4).cast().write(valid)
    }

    fn fill(&self, at: u64, leading: &[u64], numbers: &[u32]) -> Result<(), NtStatus> {
        for (index, field) in leading.iter().enumerate() {
            self.width.write(self.width.slot(at, index), *field)?;
        }
        User::new(self.width.slot(at, leading.len())).write_all(numbers)
    }
}

pub(super) struct Outgoing {
    pub(super) parcel: Parcel,
    pub(super) dropped_view: Option<u64>,
    pub(super) drops_received: bool,
}

fn read_objects(at: u64, width: Width) -> Result<Vec<Attached>, NtStatus> {
    const COUNT_LIMIT: u32 = 512;
    let handles = &Process::current().handles;
    let attach = |flags: u32, handle: u64, access: u32| {
        let handle = Handle(handle);
        let object = handles.get(handle)?;
        let access = if flags & SAME_ACCESS != 0 {
            handles.grant(handle)?.0
        } else {
            access
        };
        Ok::<_, NtStatus>(Attached { object, access })
    };
    let flags = User::<u32>::new(at).read()?;
    let first = width.read(width.slot(at, 1))?;
    let [kind_or_count, access] = User::new(width.slot(at, 2)).read()?;
    if flags & IS_INDIRECT == 0 {
        return Ok(vec![attach(flags, first, access)?]);
    }
    if kind_or_count > COUNT_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    User::<[u32; 4]>::new(first)
        .read_all(kind_or_count as usize)?
        .into_iter()
        .map(|[flags, handle, _, access]| attach(flags, handle.into(), access))
        .collect()
}

pub(super) fn outgoing(
    data: Vec<u8>,
    attributes: User<u8>,
    width: Width,
) -> Result<Outgoing, NtStatus> {
    let mut outgoing = Outgoing {
        parcel: Parcel {
            data,
            ..Parcel::default()
        },
        dropped_view: None,
        drops_received: false,
    };
    let Some((attributes, valid)) = Attributes::new(attributes, width)? else {
        return Ok(outgoing);
    };
    let given = |flag: u32| attributes.field(flag).filter(|_| valid & flag != 0);
    if let Some(at) = given(attribute::VIEW) {
        let flags = User::<u32>::new(at).read()?;
        let base = width.read(width.slot(at, 2))?;
        let does_unmap = flags & UNMAPS_EXISTING != 0;
        if base != 0 {
            let region = Process::current().views.get(base);
            outgoing.parcel.attachments.region = Some(region.ok_or(NtStatus::INVALID_PARAMETER)?);
            outgoing.dropped_view = does_unmap.then_some(base);
        } else {
            outgoing.drops_received = does_unmap;
        }
    }
    if let Some(at) = given(attribute::CONTEXT) {
        outgoing.parcel.context = Some(width.read(width.slot(at, 1))?);
    }
    if let Some(at) = given(attribute::HANDLE) {
        outgoing.parcel.attachments.objects = read_objects(at, width)?;
    }
    Ok(outgoing)
}

pub(super) fn hand_over(
    delivery: &Delivery,
    to: MessageAt,
    len: User<u64>,
    attributes: User<u8>,
) -> Result<(), NtStatus> {
    let Delivery {
        message,
        kind,
        port,
        ..
    } = delivery;
    let data = message.data();
    let total = data.len() + to.header_len();
    let objects = message.with_attachments(|given| given.objects.len());
    let region = message.with_attachments(|given| given.region.take());
    let keeps = delivery.is_open || objects != 0 || region.is_some();
    let tells_kept = keeps && !port.is_classic();
    let header = Header {
        data_len: data.len() as u16,
        total_len: total as u16,
        kind: *kind as u16
            | if tells_kept { CONTINUATION_REQUIRED } else { 0 }
            | if message.is_of_kernel() {
                FROM_KERNEL
            } else {
                0
            },
        data_offset: match message.data_offset() {
            0 => 0,
            at => to.total_from_kernel(at.into()) as u16,
        },
        client: message.writer(),
        id: message.id,
    };
    to.write(&header, &data)?;
    if let Some(len) = len.given() {
        len.write(total as u64)?;
    }
    let Some((attributes, _)) = Attributes::new(attributes, to.width)? else {
        return Ok(());
    };
    let mut valid = 0;
    if let Some(at) = attributes.field(attribute::CONTEXT) {
        let side = if Arc::ptr_eq(message.origin(), port) {
            Side::Origin
        } else {
            Side::Answerer
        };
        let contexts = [port.context(), message.context(side)];
        attributes.fill(at, &contexts, &[delivery.sequence, message.id, 0])?;
        valid |= attribute::CONTEXT;
    }
    let process = Process::current();
    if let Some(at) = attributes.field(attribute::VIEW)
        && let Some(region) = region
    {
        let len = region.len;
        let base = process.views.map(&process.memory, region)?;
        process.views.remember(message.id, base);
        attributes.fill(at, &[0, 0, base, len], &[])?;
        valid |= attribute::VIEW;
    }
    if objects != 0
        && let Some(at) = attributes.field(attribute::HANDLE)
    {
        if port.flags() & TAKES_MANY_HANDLES != 0 {
            process.views.keep(message.clone());
            attributes.fill(at, &[IS_INDIRECT.into(), 0], &[objects as u32, 0])?;
        } else {
            let sent = message
                .with_attachments(|given| std::mem::take(&mut given.objects))
                .remove(0);
            let kind = sent.object.attached_kind();
            let handle = process.handles.insert(sent.object, sent.access, false);
            attributes.fill(at, &[0, handle.0], &[kind, sent.access])?;
        }
        valid |= attribute::HANDLE;
    }
    if let Some(at) = attributes
        .field(attribute::TOKEN)
        .filter(|_| port.role() != Role::Client)
    {
        let token = message.sender_token();
        let token = token.expect::<Token>()?;
        let identifiers = Fields::default()
            .word(token.id)
            .word(token.logon())
            .word(token.modified());
        User::new(at).write_all(&identifiers.into_bytes())?;
        valid |= attribute::TOKEN;
    }
    attributes.set_valid(valid)
}
