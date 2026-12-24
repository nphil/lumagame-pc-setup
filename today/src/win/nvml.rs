//! The graphics card's readings, from the library Nvidia's driver installs, loaded when first asked for so
//! that the program also runs without it.

use std::ffi::{CStr, c_char, c_uint, c_void};
use std::sync::LazyLock;

use super::sys;
use crate::types::Card;

type Device = *mut c_void;
type One<T> = unsafe extern "C" fn(Device, *mut T) -> i32;
type Sensor = unsafe extern "C" fn(Device, c_uint, *mut c_uint) -> i32;
type Text = unsafe extern "C" fn(Device, *mut c_char, c_uint) -> i32;
type Version = unsafe extern "C" fn(*mut c_char, c_uint) -> i32;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct MemoryInfo {
    total: u64,
    free: u64,
    used: u64,
}

struct Nvml {
    device: Device,
    name: Text,
    busy: One<Utilization>,
    temperature: Sensor,
    power: One<c_uint>,
    limit: One<c_uint>,
    memory: One<MemoryInfo>,
    clock: Sensor,
    fan: One<c_uint>,
    held_by: One<u64>,
    driver: Version,
    firmware: Text,
}

// SAFETY: NVML's calls may be made from any thread; the handle is only read.
unsafe impl Send for Nvml {}
// SAFETY: as above.
unsafe impl Sync for Nvml {}

static NVML: LazyLock<Option<Nvml>> = LazyLock::new(load);

fn load() -> Option<Nvml> {
    let dll = sys::library("nvml.dll").ok()?;
    // SAFETY: each type below is the documented signature of the function named.
    unsafe {
        let init: unsafe extern "C" fn() -> i32 = sys::function(dll, "nvmlInit_v2\0").ok()?;
        let first: unsafe extern "C" fn(c_uint, *mut Device) -> i32 = sys::function(dll, "nvmlDeviceGetHandleByIndex_v2\0").ok()?;
        let mut device = std::ptr::null_mut();
        if init() != 0 || first(0, &mut device) != 0 {
            return None;
        }
        Some(Nvml {
            device,
            name: sys::function(dll, "nvmlDeviceGetName\0").ok()?,
            busy: sys::function(dll, "nvmlDeviceGetUtilizationRates\0").ok()?,
            temperature: sys::function(dll, "nvmlDeviceGetTemperature\0").ok()?,
            power: sys::function(dll, "nvmlDeviceGetPowerUsage\0").ok()?,
            limit: sys::function(dll, "nvmlDeviceGetEnforcedPowerLimit\0").ok()?,
            memory: sys::function(dll, "nvmlDeviceGetMemoryInfo\0").ok()?,
            clock: sys::function(dll, "nvmlDeviceGetClockInfo\0").ok()?,
            fan: sys::function(dll, "nvmlDeviceGetFanSpeed\0").ok()?,
            held_by: sys::function(dll, "nvmlDeviceGetCurrentClocksThrottleReasons\0").ok()?,
            driver: sys::function(dll, "nvmlSystemGetDriverVersion\0").ok()?,
            firmware: sys::function(dll, "nvmlDeviceGetVbiosVersion\0").ok()?,
        })
    }
}

fn string(fill: impl FnOnce(*mut c_char, c_uint) -> i32) -> Option<String> {
    let mut buffer = [0u8; 96];
    if fill(buffer.as_mut_ptr().cast(), buffer.len() as c_uint) != 0 {
        return None;
    }
    Some(CStr::from_bytes_until_nul(&buffer).ok()?.to_string_lossy().into_owned())
}

/// Why the card runs below its best, in words. Running idle or at its own clock limit is no reason.
fn reason(bits: u64) -> Option<String> {
    let why = if bits & (0x20 | 0x40) != 0 {
        "heat"
    } else if bits & (0x8 | 0x80) != 0 {
        "the power supply"
    } else if bits & 0x4 != 0 {
        "its power limit"
    } else {
        return None;
    };
    Some(why.to_string())
}

fn read<T: Default>(device: Device, call: One<T>) -> Option<T> {
    let mut value = T::default();
    // SAFETY: the device is valid and `value` is what the call writes.
    (unsafe { call(device, &mut value) } == 0).then_some(value)
}

fn sensor(device: Device, call: Sensor) -> Option<u32> {
    let mut value = 0;
    // SAFETY: the device is valid; sensor 0 is the card's own temperature and its graphics clock.
    (unsafe { call(device, 0, &mut value) } == 0).then_some(value)
}

pub fn card() -> Option<Card> {
    let n = NVML.as_ref()?;
    let device = n.device;
    let memory = read(device, n.memory)?;
    Some(Card {
        // SAFETY: the buffer and its length are given as they are.
        name: string(|at, size| unsafe { (n.name)(device, at, size) })?,
        busy: read(device, n.busy)?.gpu,
        celsius: sensor(device, n.temperature),
        watts: read(device, n.power).map(|mw| (mw + 500) / 1000),
        limit_watts: read(device, n.limit).map(|mw| (mw + 500) / 1000),
        memory_used_mb: memory.used >> 20,
        memory_mb: memory.total >> 20,
        mhz: sensor(device, n.clock).unwrap_or(0),
        fan: read(device, n.fan),
        held_by: read(device, n.held_by).and_then(reason),
    })
}

pub fn driver() -> Option<String> {
    let n = NVML.as_ref()?;
    // SAFETY: the buffer and its length are given as they are.
    string(|at, size| unsafe { (n.driver)(at, size) })
}

pub fn firmware() -> Option<String> {
    let n = NVML.as_ref()?;
    // SAFETY: the device is valid; the buffer and its length are given as they are.
    string(|at, size| unsafe { (n.firmware)(n.device, at, size) }).map(|v| v.to_ascii_uppercase())
}
