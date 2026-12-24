//! The readings the service can take itself, without rights.

use std::net::{IpAddr, ToSocketAddrs};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

use super::{nvml, sys};
use crate::app::Machine;
use crate::types::{Card, Memory, Processor};

#[derive(Clone, Copy)]
struct Times {
    at: Instant,
    idle: u64,
    all: u64,
}

fn times() -> Option<Times> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (zero, zero, zero);
    // SAFETY: three structures to be written.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    // The kernel's time includes the idle time.
    Some(Times { at: Instant::now(), idle: ticks(idle), all: ticks(kernel) + ticks(user) })
}

#[derive(Default)]
pub struct WinMachine {
    before: Mutex<Option<Times>>,
}

impl WinMachine {
    fn busy(&self) -> u32 {
        let mut before = self.before.lock().unwrap_or_else(|e| e.into_inner());
        // After a pause the average since then would say nothing about now.
        if before.is_none_or(|b| b.at.elapsed() > Duration::from_secs(3)) {
            *before = times();
            std::thread::sleep(Duration::from_millis(100));
        }
        let (Some(was), Some(is)) = (*before, times()) else { return 0 };
        *before = Some(is);
        let all = is.all.saturating_sub(was.all);
        if all == 0 {
            return 0;
        }
        (100 * all.saturating_sub(is.idle.saturating_sub(was.idle)) / all).min(100) as u32
    }
}

impl Machine for WinMachine {
    fn name(&self) -> String {
        let mut buffer = [0u16; 256];
        let mut length = buffer.len() as u32;
        // SAFETY: the buffer is as long as said.
        if unsafe { GetComputerNameExW(ComputerNameDnsHostname, buffer.as_mut_ptr(), &mut length) } == 0 {
            return "PC".into();
        }
        String::from_utf16_lossy(&buffer[..length as usize])
    }

    fn addresses(&self) -> Vec<IpAddr> {
        (self.name().as_str(), 0).to_socket_addrs().map(|found| found.map(|a| a.ip()).collect()).unwrap_or_default()
    }

    fn card(&self) -> Option<Card> {
        nvml::card()
    }

    fn driver(&self) -> Option<String> {
        nvml::driver()
    }

    fn firmware(&self) -> Option<String> {
        nvml::firmware()
    }

    fn processor(&self) -> Processor {
        let name = sys::registry_text(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").unwrap_or_default();
        // "12th Gen Intel(R) Core(TM) i7-12700K" reads as "Intel Core i7-12700K".
        let name = name.replace("(R)", "").replace("(TM)", "");
        let name = name.split_once("Gen ").map_or(name.as_str(), |(_, rest)| rest).to_string();
        Processor { name, busy: self.busy() }
    }

    fn memory(&self) -> Memory {
        let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: the structure says its own size.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return Memory { used_mb: 0, total_mb: 0 };
        }
        Memory { used_mb: status.ullTotalPhys.saturating_sub(status.ullAvailPhys) >> 20, total_mb: status.ullTotalPhys >> 20 }
    }
}
