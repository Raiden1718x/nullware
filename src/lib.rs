//! Minimal driver for the Alienware/Dell G-series "AWCC" ACPI-WMI interface
//! (WMI class `root\WMI:AWCCWmiMethodFunction`, a.k.a. WMAX).
//!
//! Every method takes one u32 (`arg2`) packed as
//! `operation | arg1 << 8 | arg2 << 16 | arg3 << 24` and returns one u32 (`argr`).
//! Operation codes follow the Linux `alienware-wmi-wmax` driver.
//!
//! Deliberately NOT implemented: manual fan speed / fan boost writes and every
//! overclocking method. Only firmware-defined profiles are ever selected, so the
//! BIOS keeps enforcing its own thermal limits.

pub mod rgb;

use std::fmt;
use windows::core::{BSTR, HSTRING};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4, VT_UI4};
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Wmi::*;

const CLASS: &str = "AWCCWmiMethodFunction";

// Thermal_Information operations
const OP_SYS_DESCRIPTION: u8 = 0x02;
const OP_RESOURCE_ID: u8 = 0x03;
const OP_TEMPERATURE: u8 = 0x04;
const OP_FAN_RPM: u8 = 0x05;
const OP_FAN_MAX_RPM: u8 = 0x09;
const OP_CURRENT_PROFILE: u8 = 0x0B;
const OP_FAN_BOOST: u8 = 0x0C;
// Thermal_Control operations
const OP_ACTIVATE_PROFILE: u8 = 0x01;
// GameShiftStatus operations
const OP_TOGGLE_GAME_SHIFT: u8 = 0x01;
const OP_GET_GAME_SHIFT: u8 = 0x02;

const WMAX_ERROR: u32 = 0xFFFF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Balanced,
    Performance,
    Cool,
    Quiet,
    Battery,
    GMode,
}

impl Profile {
    pub fn id(self) -> u8 {
        match self {
            Profile::Balanced => 0xA0,
            Profile::Performance => 0xA1,
            Profile::Cool => 0xA2,
            Profile::Quiet => 0xA3,
            Profile::Battery => 0xA5,
            Profile::GMode => 0xAB,
        }
    }
    pub fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            0xA0 => Profile::Balanced,
            0xA1 => Profile::Performance,
            0xA2 => Profile::Cool,
            0xA3 => Profile::Quiet,
            0xA5 => Profile::Battery,
            0xAB => Profile::GMode,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Profile::Balanced => "Balanced",
            Profile::Performance => "Performance",
            Profile::Cool => "Cool",
            Profile::Quiet => "Quiet",
            Profile::Battery => "Battery Saver",
            Profile::GMode => "G-mode",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "balanced" => Profile::Balanced,
            "performance" | "perf" => Profile::Performance,
            "cool" => Profile::Cool,
            "quiet" => Profile::Quiet,
            "battery" | "battery-saver" | "lowpower" => Profile::Battery,
            "gmode" | "g-mode" => Profile::GMode,
            _ => return None,
        })
    }
}

#[derive(Debug)]
pub struct Error(pub String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Error(format!("WMI: {e}"))
    }
}
pub type Result<T> = std::result::Result<T, Error>;

pub struct Fan {
    pub id: u8,
    pub rpm: u32,
    pub max_rpm: u32,
    pub boost: u32,
}
pub struct Temp {
    pub id: u8,
    pub celsius: u32,
}
pub struct Status {
    pub profile: Option<Profile>,
    pub raw_profile: u32,
    pub gmode: bool,
    pub fans: Vec<Fan>,
    pub temps: Vec<Temp>,
}

pub struct Awcc {
    svc: IWbemServices,
    path: BSTR,
    in_sig: IWbemClassObject,
    fan_ids: Vec<u8>,
    temp_ids: Vec<u8>,
    profiles: Vec<Profile>,
}

/// Call once per thread before `Awcc::open`.
pub fn com_init() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        // Fails harmlessly if already set for the process.
        let _ = CoInitializeSecurity(
            None,
            -1,
            None,
            None,
            RPC_C_AUTHN_LEVEL_DEFAULT,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
            None,
        );
    }
    Ok(())
}

impl Awcc {
    pub fn open() -> Result<Self> {
        unsafe {
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let svc = loc.ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )?;
            CoSetProxyBlanket(
                &svc,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;

            // Find the single instance's object path.
            let en = svc.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(format!("SELECT * FROM {CLASS}")),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            let mut objs = [None];
            let mut n = 0u32;
            en.Next(WBEM_INFINITE, &mut objs, &mut n).ok()?;
            let inst = objs[0].take().ok_or_else(|| {
                Error("AWCC WMI interface not found (not an Alienware/G-series, or not running as admin)".into())
            })?;
            let mut v = VARIANT::default();
            inst.Get(&HSTRING::from("__PATH"), 0, &mut v, None, None)?;
            let path = var_bstr(&v).ok_or_else(|| Error("__PATH missing".into()))?;

            // Input-parameter template; every method has the same signature (arg2: u32).
            let mut class = None;
            svc.GetObject(&BSTR::from(CLASS), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
            let class = class.ok_or_else(|| Error("class object missing".into()))?;
            let mut in_sig = None;
            class.GetMethod(&HSTRING::from("Thermal_Information"), 0, &mut in_sig, std::ptr::null_mut())?;
            let in_sig = in_sig.ok_or_else(|| Error("method signature missing".into()))?;

            let mut me = Awcc { svc, path, in_sig, fan_ids: vec![], temp_ids: vec![], profiles: vec![] };
            me.discover()?;
            Ok(me)
        }
    }

    fn call(&self, method: &str, op: u8, a1: u8, a2: u8) -> Result<u32> {
        let arg = (op as u32) | (a1 as u32) << 8 | (a2 as u32) << 16;
        unsafe {
            let params = self.in_sig.SpawnInstance(0)?;
            params.Put(&HSTRING::from("arg2"), 0, &var_i32(arg as i32), 0)?;
            let mut out = None;
            self.svc.ExecMethod(
                &self.path,
                &BSTR::from(method),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &params,
                Some(&mut out),
                None,
            )?;
            let out = out.ok_or_else(|| Error(format!("{method}: no output")))?;
            let mut v = VARIANT::default();
            out.Get(&HSTRING::from("argr"), 0, &mut v, None, None)?;
            var_to_i32(&v).map(|x| x as u32).ok_or_else(|| Error(format!("{method}: bad result type")))
        }
    }

    fn info(&self, op: u8, a1: u8) -> Result<u32> {
        self.call("Thermal_Information", op, a1, 0)
    }

    fn discover(&mut self) -> Result<()> {
        let d = self.info(OP_SYS_DESCRIPTION, 0)?.to_le_bytes();
        let (fans, temps, unknown, profiles) = (d[0], d[1], d[2], d[3]);
        let mut idx = 0u8;
        let mut next = |s: &Self| -> Result<u8> {
            let r = s.info(OP_RESOURCE_ID, idx)?;
            idx += 1;
            Ok((r & 0xFF) as u8)
        };
        for _ in 0..fans {
            let id = next(self)?;
            self.fan_ids.push(id);
        }
        for _ in 0..temps {
            let id = next(self)?;
            self.temp_ids.push(id);
        }
        for _ in 0..unknown {
            next(self)?;
        }
        for _ in 0..profiles {
            if let Some(p) = Profile::from_id(next(self)?) {
                self.profiles.push(p);
            }
        }
        self.profiles.push(Profile::GMode);
        Ok(())
    }

    /// Profiles this machine's firmware reports, plus G-mode.
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn gmode(&self) -> Result<bool> {
        Ok(self.call("GameShiftStatus", OP_GET_GAME_SHIFT, 0, 0)? == 1)
    }

    pub fn current_profile(&self) -> Result<(Option<Profile>, u32)> {
        let raw = self.info(OP_CURRENT_PROFILE, 0)?;
        Ok((Profile::from_id((raw & 0xFF) as u8), raw))
    }

    pub fn status(&self) -> Result<Status> {
        let (profile, raw_profile) = self.current_profile()?;
        let fans = self
            .fan_ids
            .iter()
            .map(|&id| {
                Ok(Fan {
                    id,
                    rpm: self.info(OP_FAN_RPM, id)?,
                    max_rpm: self.info(OP_FAN_MAX_RPM, id)?,
                    boost: self.info(OP_FAN_BOOST, id)?,
                })
            })
            .collect::<Result<_>>()?;
        let temps = self
            .temp_ids
            .iter()
            .map(|&id| Ok(Temp { id, celsius: self.info(OP_TEMPERATURE, id)? }))
            .collect::<Result<_>>()?;
        Ok(Status { profile, raw_profile, gmode: self.gmode()?, fans, temps })
    }

    /// Switch to a firmware profile. Same sequence as the Linux driver:
    /// fix the G-mode (Game Shift) flag first, then activate the profile.
    pub fn set_profile(&self, p: Profile) -> Result<()> {
        if !self.profiles.contains(&p) {
            return Err(Error(format!("{} is not supported on this machine", p.name())));
        }
        let want_gmode = p == Profile::GMode;
        if self.gmode()? != want_gmode {
            self.call("GameShiftStatus", OP_TOGGLE_GAME_SHIFT, 0, 0)?;
        }
        let r = self.call("Thermal_Control", OP_ACTIVATE_PROFILE, p.id(), 0)?;
        if r == WMAX_ERROR {
            return Err(Error(format!("firmware rejected profile {}", p.name())));
        }
        Ok(())
    }
}

pub fn fan_label(id: u8) -> &'static str {
    match id {
        0x32 => "CPU fan",
        0x33 => "GPU fan",
        _ => "Fan",
    }
}
pub fn temp_label(id: u8) -> &'static str {
    match id {
        0x01 => "CPU",
        0x06 => "GPU",
        _ => "Sensor",
    }
}

/// The "profile before G-mode" is remembered in HKLM\SOFTWARE\nullware (admin-only
/// writable), not in a file: a file under ProgramData could be pre-created by a normal
/// user as a link, turning this admin process's write into an arbitrary file overwrite.
const REG_KEY: windows::core::PCWSTR = windows::core::w!("SOFTWARE\\nullware");
const REG_VAL: windows::core::PCWSTR = windows::core::w!("LastProfile");

pub fn save_last(p: Profile) {
    use windows::Win32::System::Registry::*;
    let v = p.id() as u32;
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            REG_KEY,
            REG_VAL,
            REG_DWORD.0,
            Some(&v as *const u32 as *const _),
            4,
        );
    }
}

pub fn load_last() -> Profile {
    use windows::Win32::System::Registry::*;
    let mut v = 0u32;
    let mut len = 4u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            REG_KEY,
            REG_VAL,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut len),
        )
    }
    .is_ok();
    (if ok { u8::try_from(v).ok().and_then(Profile::from_id) } else { None })
        .filter(|p| *p != Profile::GMode)
        .unwrap_or(Profile::Balanced)
}

/// Toggle G-mode, returning to whatever profile was active before it.
pub fn toggle_gmode(aw: &Awcc) -> Result<bool> {
    if aw.gmode()? {
        aw.set_profile(load_last())?;
        Ok(false)
    } else {
        if let (Some(p), _) = aw.current_profile()? {
            if p != Profile::GMode {
                save_last(p);
            }
        }
        aw.set_profile(Profile::GMode)?;
        Ok(true)
    }
}

pub fn set_profile_remembering(aw: &Awcc, p: Profile) -> Result<()> {
    if p == Profile::GMode {
        if let (Some(cur), _) = aw.current_profile()? {
            if cur != Profile::GMode {
                save_last(cur);
            }
        }
    } else {
        save_last(p);
    }
    aw.set_profile(p)
}


fn var_i32(x: i32) -> VARIANT {
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_I4;
        inner.Anonymous.lVal = x;
    }
    v
}
fn var_to_i32(v: &VARIANT) -> Option<i32> {
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_I4 || inner.vt == VT_UI4).then(|| inner.Anonymous.lVal)
    }
}
fn var_bstr(v: &VARIANT) -> Option<BSTR> {
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_BSTR).then(|| (*inner.Anonymous.bstrVal).clone())
    }
}