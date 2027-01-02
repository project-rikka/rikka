use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{
    DriverFunction, Protect, User, Width, allocate, call_function, driver_functions,
};
use rikka_nt_shared::Mutex;

use crate::{Foreign, Guid, HResult, Outcome, Scratch, status_of};

const UNKNOWN: Guid = Guid::new("00000000-0000-0000-c000-000000000046");
const AGILE: Guid = Guid::new("94ea2b94-e9cc-49e0-c0ff-ee64ca8f5b90");
const MARSHAL: Guid = Guid::new("00000003-0000-0000-c000-000000000046");

const CELL_LEN: usize = 64;
const CHUNK_LEN: usize = 0x1_0000;

/// A set of methods, after the three every interface begins with.
#[derive(Debug)]
pub struct Interface {
    pub id: Guid,
    /// The interfaces it extends, whose methods it begins with.
    pub extends: &'static [Guid],
    pub methods: fn() -> Vec<DriverFunction>,
}

/// Something of the kernel that programs use as an object.
pub trait Class: Debug + Send + Sync + 'static {
    /// The interfaces it has. A program that asks for none in particular gets
    /// the first.
    const INTERFACES: &'static [&'static Interface];

    /// Where the program has `CoCreateFreeThreadedMarshaler`, for objects that
    /// COM passes between apartments as they are.
    fn marshaler_factory() -> Option<u64> {
        None
    }
}

#[derive(Debug)]
struct Known {
    object: Arc<dyn Any + Send + Sync>,
    interfaces: &'static [&'static Interface],
    references: u32,
    marshaler_factory: Option<u64>,
    marshaler: Option<Foreign>,
}

static OBJECTS: Mutex<BTreeMap<u64, Known>> = Mutex::new(BTreeMap::new());
static FREE_CELLS: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static TABLES: Mutex<BTreeMap<usize, u64>> = Mutex::new(BTreeMap::new());

fn identity(this: u64) -> u64 {
    this & !(CELL_LEN as u64 - 1)
}

fn new_cell() -> Result<u64, NtStatus> {
    if let Some(cell) = FREE_CELLS.lock().pop() {
        return Ok(cell);
    }
    let chunk = allocate(CHUNK_LEN, Protect::READ_WRITE)?;
    let mut free = FREE_CELLS.lock();
    free.extend(chunk.step_by(CELL_LEN).map(|cell| cell as u64));
    free.pop().ok_or(NtStatus::NO_MEMORY)
}

fn common_methods() -> Result<[u64; 3], NtStatus> {
    static MADE: Mutex<Option<[u64; 3]>> = Mutex::new(None);
    let mut made = MADE.lock();
    if let Some(methods) = *made {
        return Ok(methods);
    }
    let methods = driver_functions(function_table! {
        QueryInterface => query_interface,
        AddRef => add_reference,
        Release => release,
    })?;
    let methods = [methods[0], methods[1], methods[2]];
    *made = Some(methods);
    Ok(methods)
}

fn table_of(interface: &Interface) -> Result<u64, NtStatus> {
    if let Some(table) = TABLES.lock().get(&(interface.methods as usize)) {
        return Ok(*table);
    }
    let mut methods = common_methods()?.to_vec();
    methods.extend(driver_functions(&(interface.methods)())?);
    let width = Width::of_process();
    let mut bytes = Vec::new();
    for method in methods {
        width.append(&mut bytes, method);
    }
    let table = allocate(bytes.len(), Protect::READ_WRITE)?.start as u64;
    User::new(table).write_all(&bytes)?;
    TABLES.lock().insert(interface.methods as usize, table);
    Ok(table)
}

/// Gives a program an object, and returns the address of its first interface.
/// The program owns the reference.
///
/// # Errors
///
/// Fails when there is no memory.
pub fn make<T: Class>(object: Arc<T>) -> Result<u64, NtStatus> {
    let width = Width::of_process();
    let tables = T::INTERFACES
        .iter()
        .map(|interface| table_of(interface))
        .collect::<Result<Vec<_>, _>>()?;
    let cell = new_cell()?;
    for (index, table) in tables.into_iter().enumerate() {
        width.write(width.slot(cell, index), table)?;
    }
    let known = Known {
        object,
        interfaces: T::INTERFACES,
        references: 1,
        marshaler_factory: T::marshaler_factory(),
        marshaler: None,
    };
    OBJECTS.lock().insert(cell, known);
    Ok(cell)
}

/// An object of the kernel with a reference that ends with this.
#[derive(Debug)]
pub struct Made(u64);

impl Made {
    /// Makes an object programs can use.
    ///
    /// # Errors
    ///
    /// Fails when there is no memory.
    pub fn new<T: Class>(object: Arc<T>) -> Result<Self, NtStatus> {
        make(object).map(Self)
    }

    /// The address of its interface at `place` of [`Class::INTERFACES`].
    #[must_use]
    pub fn interface(&self, place: usize) -> u64 {
        Width::of_process().slot(self.0, place)
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        release(self.0);
    }
}

/// Puts the interface `id` of a new object where `to` points.
///
/// # Errors
///
/// Fails when the object has no such interface or `to` cannot be written.
pub fn hand_out<T: Class>(object: Arc<T>, id: &Guid, to: User<u64>) -> Outcome {
    let made = make(object)?;
    let outcome = query(made, id, to);
    release(made);
    outcome
}

/// Finds the object behind the address a method was called with.
///
/// # Errors
///
/// Fails when there is none of this class.
pub fn this<T: Class>(this: u64) -> Outcome<Arc<T>> {
    let object = OBJECTS
        .lock()
        .get(&identity(this))
        .map(|known| known.object.clone());
    object
        .and_then(|object| object.downcast().ok())
        .ok_or(HResult::POINTER)
}

/// The address of the interface at `place` of [`Class::INTERFACES`] of the
/// object a method was called with.
#[must_use]
pub fn sibling(this: u64, place: usize) -> u64 {
    Width::of_process().slot(identity(this), place)
}

/// Puts another interface of the object at `this` where `to` points.
///
/// # Errors
///
/// Fails when the object has no such interface or `to` cannot be written.
pub fn query(this: u64, id: &Guid, to: User<u64>) -> Outcome {
    let width = Width::of_process();
    let identity = identity(this);
    if *id == MARSHAL
        && let Some(inner) = marshaler_of(identity)?
    {
        return ask(inner, &MARSHAL, to);
    }
    let mut objects = OBJECTS.lock();
    let known = objects.get_mut(&identity).ok_or(HResult::POINTER)?;
    let place = if *id == UNKNOWN || *id == AGILE {
        Some(0)
    } else {
        known
            .interfaces
            .iter()
            .position(|interface| interface.id == *id || interface.extends.contains(id))
    };
    let Some(place) = place else {
        let object = &known.object;
        tracing::debug!(%id, ?object, "object has no such interface");
        width.write(to.address(), 0)?;
        return Err(HResult::NO_INTERFACE);
    };
    width.write(to.address(), width.slot(identity, place))?;
    known.references += 1;
    Ok(HResult::OK)
}

fn marshaler_of(identity: u64) -> Outcome<Option<u64>> {
    let factory = {
        let objects = OBJECTS.lock();
        let known = objects.get(&identity).ok_or(HResult::POINTER)?;
        if let Some(marshaler) = &known.marshaler {
            return Ok(Some(marshaler.address()));
        }
        known.marshaler_factory
    };
    let Some(factory) = factory else {
        return Ok(None);
    };
    let scratch = Scratch::new()?;
    let made = scratch.slot::<u64>(0);
    made.write(0)?;
    let answer = HResult(call_function(factory, &[identity, made.address()])? as u32);
    if answer != HResult::OK {
        return Err(answer);
    }
    let marshaler = Foreign::adopt(Width::of_process().read(made.address())?);
    let mut objects = OBJECTS.lock();
    let known = objects.get_mut(&identity).ok_or(HResult::POINTER)?;
    if let Some(first) = &known.marshaler {
        let first = first.address();
        drop(objects);
        marshaler.release();
        return Ok(Some(first));
    }
    let address = marshaler.address();
    known.marshaler = Some(marshaler);
    Ok(Some(address))
}

fn ask(object: u64, id: &Guid, to: User<u64>) -> Outcome {
    let scratch = Scratch::new()?;
    let wanted = scratch.slot::<Guid>(0);
    wanted.write(*id)?;
    match HResult(Foreign::adopt(object).call(0, &[wanted.address(), to.address()])?) {
        HResult::OK => Ok(HResult::OK),
        refused => Err(refused),
    }
}

fn query_interface(this: u64, id: User<Guid>, to: User<u64>) -> u32 {
    let outcome = id
        .read()
        .map_err(HResult::from)
        .and_then(|id| query(this, &id, to));
    status_of(outcome)
}

fn add_reference(this: u64) -> u32 {
    match OBJECTS.lock().get_mut(&identity(this)) {
        Some(known) => {
            known.references += 1;
            known.references
        }
        None => 0,
    }
}

fn release(this: u64) -> u32 {
    let identity = identity(this);
    let mut objects = OBJECTS.lock();
    let Some(known) = objects.get_mut(&identity) else {
        return 0;
    };
    known.references -= 1;
    if known.references > 0 {
        return known.references;
    }
    let gone = objects.remove(&identity);
    drop(objects);
    if let Some(marshaler) = gone.and_then(|gone| gone.marshaler) {
        marshaler.release();
    }
    FREE_CELLS.lock().push(identity);
    0
}
