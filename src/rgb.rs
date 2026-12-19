//! Keyboard lighting for Dell G-series / Alienware "AW-ELC" controllers
//! (USB `187C:0550`, `187C:0551`, ... — AlienFX "APIv4").
//!
//! Protocol (as documented by the alienfx-tools and OpenRGB projects):
//! every command is a 33-byte HID *output* report (34 with the leading
//! report ID 0). Byte 0 of the payload is always `0x03`, byte 1 the command.
//! The reply comes back as a 34-byte input report. (The G15's controller
//! exposes no feature reports: InputLen = OutputLen = 34, FeatureLen = 0.)
//!
//! Static colors are applied as an "animation": begin, then per zone
//! select-zone + add-action(color), then finish. Writing that animation into
//! the controller's default slot and marking it as startup makes the color
//! survive reboots with no software running.

use crate::{Error, Result};
use hidapi::{HidApi, HidDevice};
use std::{thread, time::Duration};

pub const VID: u16 = 0x187C;
/// Known AW-ELC keyboard controllers. 0x0550/0x0551 = Dell G15 family.
const PIDS: &[u16] = &[0x0550, 0x0551, 0x0552, 0x0553];

const REPORT_LEN: usize = 34; // report ID + 33 bytes

const CMD_REPORT: u8 = 0x20;
const CMD_USER_ANIM: u8 = 0x21;
const CMD_SELECT_ZONES: u8 = 0x23;
const CMD_ADD_ACTION: u8 = 0x24;
const CMD_DIM: u8 = 0x26;

const REPORT_FIRMWARE: u8 = 0x00;
const REPORT_CONFIG: u8 = 0x02;

const ANIM_NEW: u16 = 0x0001;
const ANIM_FINISH_SAVE: u16 = 0x0002;
const ANIM_FINISH_PLAY: u16 = 0x0003;
const ANIM_REMOVE: u16 = 0x0004;
const ANIM_SET_DEFAULT: u16 = 0x0006;
const ANIM_SET_STARTUP: u16 = 0x0007;

const SLOT_LIVE: u16 = 0xFFFF; // non-saved, applies immediately
const SLOT_DEFAULT: u16 = 0x0061; // persisted in controller flash

const ACTION_COLOR: u8 = 0x00;
const COLOR_DURATION: u16 = 2000;
const COLOR_TEMPO: u16 = 0x00FA;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Accepts `#ff2d55`, `ff2d55`, `255,45,85` or a few names.
    pub fn parse(s: &str) -> Option<Rgb> {
        let s = s.trim().to_ascii_lowercase();
        let named = match s.as_str() {
            "red" => Some(Rgb(255, 0, 0)),
            "green" => Some(Rgb(0, 255, 0)),
            "blue" => Some(Rgb(0, 0, 255)),
            "white" => Some(Rgb(255, 255, 255)),
            "cyan" => Some(Rgb(0, 255, 255)),
            "magenta" | "pink" => Some(Rgb(255, 0, 255)),
            "yellow" => Some(Rgb(255, 255, 0)),
            "orange" => Some(Rgb(255, 100, 0)),
            "purple" => Some(Rgb(140, 0, 255)),
            "nullware" => Some(Rgb(255, 45, 85)),
            "off" | "black" => Some(Rgb(0, 0, 0)),
            _ => None,
        };
        if named.is_some() {
            return named;
        }
        if let Some(parts) = s.split(',').map(|p| p.trim().parse::<u8>().ok()).collect::<Option<Vec<_>>>() {
            if parts.len() == 3 {
                return Some(Rgb(parts[0], parts[1], parts[2]));
            }
        }
        let hex = s.trim_start_matches('#');
        if hex.len() == 6 {
            let v = u32::from_str_radix(hex, 16).ok()?;
            return Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
        }
        None
    }
}

impl std::fmt::Display for Rgb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

pub struct Info {
    pub pid: u16,
    pub firmware: String,
    pub platform: u16,
    pub zones: u8,
}

pub struct Keyboard {
    dev: HidDevice,
    pub pid: u16,
    zones: Vec<u8>,
}

fn herr(e: hidapi::HidError) -> Error {
    Error(format!("HID: {e}"))
}

impl Keyboard {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().map_err(herr)?;
        let info = api
            .device_list()
            .find(|d| d.vendor_id() == VID && PIDS.contains(&d.product_id()))
            .ok_or_else(|| Error("no supported keyboard lighting controller (187C:055x) found".into()))?;
        let pid = info.product_id();
        let dev = info.open_device(&api).map_err(herr)?;
        let mut kb = Keyboard { dev, pid, zones: vec![] };
        let n = kb.info()?.zones.clamp(1, 24);
        kb.zones = (0..n).collect();
        Ok(kb)
    }

    pub fn zone_count(&self) -> usize {
        self.zones.len()
    }

    fn send(&self, payload: &[u8]) -> Result<[u8; REPORT_LEN]> {
        let mut buf = [0u8; REPORT_LEN];
        buf[1] = 0x03;
        buf[2..2 + payload.len()].copy_from_slice(payload);
        self.dev.write(&buf).map_err(herr)?;
        // The controller drops commands if hammered; finishing an animation takes longer.
        let slow = payload[0] == CMD_USER_ANIM
            && matches!(u16::from_be_bytes([payload[1], payload[2]]), ANIM_FINISH_PLAY | ANIM_FINISH_SAVE);
        thread::sleep(Duration::from_millis(if slow { 300 } else { 40 }));
        let mut resp = [0u8; REPORT_LEN];
        if self.dev.get_input_report(&mut resp).is_err() {
            let _ = self.dev.read_timeout(&mut resp, 200);
        }
        Ok(resp)
    }

    fn report(&self, sub: u8) -> Result<[u8; REPORT_LEN]> {
        self.send(&[CMD_REPORT, sub])
    }

    pub fn info(&self) -> Result<Info> {
        let fw = self.report(REPORT_FIRMWARE)?;
        let cfg = self.report(REPORT_CONFIG)?;
        Ok(Info {
            pid: self.pid,
            firmware: format!("{}.{}.{}", fw[4], fw[5], fw[6]),
            platform: u16::from_be_bytes([cfg[4], cfg[5]]),
            zones: cfg[6],
        })
    }

    fn anim(&self, sub: u16, slot: u16) -> Result<()> {
        let [s1, s2] = sub.to_be_bytes();
        let [a1, a2] = slot.to_be_bytes();
        self.send(&[CMD_USER_ANIM, s1, s2, a1, a2, 0, 0]).map(|_| ())
    }

    fn select(&self, zone: u8) -> Result<()> {
        self.send(&[CMD_SELECT_ZONES, 1, 0, 1, zone]).map(|_| ())
    }

    fn color_action(&self, c: Rgb) -> Result<()> {
        let [d1, d2] = COLOR_DURATION.to_be_bytes();
        let [t1, t2] = COLOR_TEMPO.to_be_bytes();
        self.send(&[CMD_ADD_ACTION, ACTION_COLOR, d1, d2, t1, t2, c.0, c.1, c.2]).map(|_| ())
    }

    fn write_zones(&self, colors: &[Rgb]) -> Result<()> {
        for (i, &z) in self.zones.iter().enumerate() {
            self.select(z)?;
            self.color_action(colors[i % colors.len()])?;
        }
        Ok(())
    }

    /// Set every zone (one color) or each zone in turn (several colors, cycled).
    /// With `persist`, also store it as the power-on default.
    pub fn set_colors(&self, colors: &[Rgb], persist: bool) -> Result<()> {
        if colors.is_empty() {
            return Err(Error("no colors given".into()));
        }
        self.anim(ANIM_NEW, SLOT_LIVE)?;
        self.write_zones(colors)?;
        self.anim(ANIM_FINISH_PLAY, SLOT_LIVE)?;
        if persist {
            let _ = self.anim(ANIM_REMOVE, SLOT_DEFAULT);
            self.anim(ANIM_NEW, SLOT_DEFAULT)?;
            self.write_zones(colors)?;
            self.anim(ANIM_FINISH_SAVE, SLOT_DEFAULT)?;
            self.anim(ANIM_SET_DEFAULT, SLOT_DEFAULT)?;
            self.anim(ANIM_SET_STARTUP, SLOT_DEFAULT)?;
        }
        Ok(())
    }

    /// Brightness 0–100 % (sent to the controller as a dim percentage).
    pub fn set_brightness(&self, percent: u8) -> Result<()> {
        let dim = 100 - percent.min(100);
        let mut p = vec![CMD_DIM, dim, 0, self.zones.len() as u8];
        p.extend_from_slice(&self.zones);
        self.send(&p).map(|_| ())
    }
}
