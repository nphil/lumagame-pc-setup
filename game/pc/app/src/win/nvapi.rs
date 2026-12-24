//! The one driver setting the helper changes: how large Nvidia's shader cache may grow, for all programs
//! (the "Shader Cache Size" of the control panel's global profile). Only NVAPI reaches it.

use std::ffi::c_void;

use super::sys;

/// `NVDRS_SETTING_V1`: its size, and where the fields used here stand in it.
const SIZE: usize = 12320;
const ID_AT: usize = 4100;
const VALUE_AT: usize = 8220;

const SHADER_CACHE_SIZE: u32 = 0x00ac_8497;
/// In MB. The driver's own default is far smaller.
const KEPT_MB: u32 = 16384;
/// `NVAPI_SETTING_NOT_FOUND`: the profile says nothing, so the driver's default counts.
const NOT_FOUND: i32 = -160;

type Status = i32;
type Session = *mut c_void;
type Profile = *mut c_void;

struct Api {
    query: unsafe extern "C" fn(u32) -> *const c_void,
}

impl Api {
    fn load() -> Result<Api, String> {
        let dll = sys::library("nvapi64.dll").map_err(|_| "Nvidia's driver is not there.")?;
        // SAFETY: the one function the library exports by name, with its documented signature.
        let query = unsafe { sys::function(dll, "nvapi_QueryInterface\0") }.map_err(|_| "Nvidia's driver cannot be asked.")?;
        Ok(Api { query })
    }

    /// The function with this number.
    ///
    /// # Safety
    /// `T` must be the function pointer type that goes with `id`.
    unsafe fn get<T: Copy>(&self, id: u32) -> Result<T, String> {
        // SAFETY: the query takes any number and returns null for an unknown one.
        let at = unsafe { (self.query)(id) };
        if at.is_null() {
            return Err("Nvidia's driver does not offer this.".into());
        }
        // SAFETY: the caller vouches for the type; a function pointer is one pointer wide.
        Ok(unsafe { std::mem::transmute_copy(&at) })
    }
}

fn ok(status: Status) -> Result<(), String> {
    if status == 0 { Ok(()) } else { Err(format!("Nvidia's driver refused (code {status}).")) }
}

/// Sets the cache to 16 GB (`true`) or back to the driver's default (`false`), or only looks. Returns whether
/// it is 16 GB.
pub fn shader_store(set: Option<bool>) -> Result<bool, String> {
    let api = Api::load()?;
    // SAFETY: each number goes with the signature written beside it (nvapi.h, the DRS functions).
    unsafe {
        let initialize: unsafe extern "C" fn() -> Status = api.get(0x0150_e828)?;
        let create: unsafe extern "C" fn(*mut Session) -> Status = api.get(0x0694_d52e)?;
        let destroy: unsafe extern "C" fn(Session) -> Status = api.get(0xdad9_cff8)?;
        let load: unsafe extern "C" fn(Session) -> Status = api.get(0x375d_bd6b)?;
        let global: unsafe extern "C" fn(Session, *mut Profile) -> Status = api.get(0x617b_ff9f)?;
        ok(initialize())?;
        let mut session = std::ptr::null_mut();
        ok(create(&mut session))?;
        let result = (|| {
            ok(load(session))?;
            let mut profile = std::ptr::null_mut();
            ok(global(session, &mut profile))?;
            if let Some(on) = set {
                let save: unsafe extern "C" fn(Session) -> Status = api.get(0xfcbc_7e14)?;
                if on {
                    let write: unsafe extern "C" fn(Session, Profile, *mut c_void) -> Status = api.get(0x577d_d202)?;
                    let mut setting = setting();
                    setting[VALUE_AT / 4] = KEPT_MB;
                    ok(write(session, profile, setting.as_mut_ptr().cast()))?;
                } else {
                    let delete: unsafe extern "C" fn(Session, Profile, u32) -> Status = api.get(0xe4a2_6362)?;
                    match delete(session, profile, SHADER_CACHE_SIZE) {
                        NOT_FOUND => {}
                        status => ok(status)?,
                    }
                }
                ok(save(session))?;
            }
            let read: unsafe extern "C" fn(Session, Profile, u32, *mut c_void) -> Status = api.get(0x73bf_8338)?;
            let mut setting = setting();
            match read(session, profile, SHADER_CACHE_SIZE, setting.as_mut_ptr().cast()) {
                NOT_FOUND => Ok(false),
                status => ok(status).map(|()| setting[VALUE_AT / 4] == KEPT_MB),
            }
        })();
        destroy(session);
        result
    }
}

/// An empty setting structure, with its version and which setting it is about.
fn setting() -> Vec<u32> {
    let mut setting = vec![0u32; SIZE / 4];
    setting[0] = (1 << 16) | SIZE as u32;
    setting[ID_AT / 4] = SHADER_CACHE_SIZE;
    setting
}
