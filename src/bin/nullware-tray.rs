//! Tray app: G-mode toggle (Ctrl+Alt+G), power profiles, live fan/temp tooltip.
#![windows_subsystem = "windows"]

use nullware::*;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;

const TASK_NAME: &str = "nullware tray";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const REFRESH: Duration = Duration::from_secs(3);

fn main() {
    unsafe {
        let _m = CreateMutexW(None, true, w!("Global\\nullware-tray-single-instance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }
    if let Err(e) = run() {
        unsafe {
            let msg = windows::core::HSTRING::from(format!("nullware failed to start:\n{e}"));
            MessageBoxW(None, &msg, w!("nullware"), MB_ICONERROR);
        }
    }
}

fn icon(gmode: bool) -> Icon {
    // The nullware mark: an empty-set glyph (ring + slash), anti-aliased.
    // Red when G-mode is on, light grey otherwise.
    let (r, g, b) = if gmode { (255, 59, 48) } else { (210, 210, 215) };
    let mut px = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let d = (dx * dx + dy * dy).sqrt();
            let ring = 1.0 - ((d - 10.5).abs() - 2.0).clamp(0.0, 1.0);
            // Slash from bottom-left to top-right, extending a bit past the ring.
            let along = (dx - dy) / 2f32.sqrt();
            let across = ((dx + dy) / 2f32.sqrt()).abs();
            let slash = if along.abs() <= 14.5 { 1.0 - (across - 1.6).clamp(0.0, 1.0) } else { 0.0 };
            let a = (ring.max(slash) * 255.0) as u8;
            px.extend_from_slice(&[r, g, b, a]);
        }
    }
    Icon::from_rgba(px, 32, 32).expect("icon")
}

struct Ui {
    tray: TrayIcon,
    status: MenuItem,
    gmode: CheckMenuItem,
    profiles: Vec<(Profile, CheckMenuItem)>,
    autostart: CheckMenuItem,
    quit: MenuItem,
    last_gmode: Option<bool>,
}

impl Ui {
    fn refresh(&mut self, aw: &Awcc) {
        match aw.status() {
            Ok(s) => {
                let temps: Vec<String> = s.temps.iter().map(|t| format!("{} {}°C", temp_label(t.id), t.celsius)).collect();
                let fans: Vec<String> = s.fans.iter().map(|f| format!("{}", f.rpm)).collect();
                let pname = s.profile.map(|p| p.name()).unwrap_or("Unknown");
                let line = format!("{pname} · {} · fans {} rpm", temps.join(" "), fans.join("/"));
                self.status.set_text(&line);
                let _ = self.tray.set_tooltip(Some(format!("nullware — {line}")));
                self.gmode.set_checked(s.gmode);
                for (p, item) in &self.profiles {
                    item.set_checked(s.profile == Some(*p));
                }
                if self.last_gmode != Some(s.gmode) {
                    let _ = self.tray.set_icon(Some(icon(s.gmode)));
                    self.last_gmode = Some(s.gmode);
                }
            }
            Err(e) => {
                self.status.set_text(&format!("Error: {e}"));
                let _ = self.tray.set_tooltip(Some(format!("nullware — error: {e}")));
            }
        }
    }
}

fn autostart_enabled() -> bool {
    Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn set_autostart(on: bool) -> bool {
    let mut cmd = Command::new("schtasks");
    if on {
        let exe = std::env::current_exe().unwrap_or_default();
        cmd.args(["/Create", "/F", "/SC", "ONLOGON", "/RL", "HIGHEST", "/TN", TASK_NAME, "/TR"])
            .arg(format!("\"{}\"", exe.display()));
    } else {
        cmd.args(["/Delete", "/F", "/TN", TASK_NAME]);
    }
    cmd.creation_flags(CREATE_NO_WINDOW).status().map(|s| s.success()).unwrap_or(false)
}

fn run() -> Result<()> {
    com_init()?;
    let aw = Awcc::open()?;

    let menu = Menu::new();
    let status = MenuItem::new("…", false, None);
    let gmode = CheckMenuItem::new("G-mode\tCtrl+Alt+G", true, false, None);
    let profiles: Vec<(Profile, CheckMenuItem)> = aw
        .profiles()
        .iter()
        .filter(|p| **p != Profile::GMode)
        .map(|&p| (p, CheckMenuItem::new(p.name(), true, false, None)))
        .collect();
    let autostart = CheckMenuItem::new("Start at logon", true, autostart_enabled(), None);
    let quit = MenuItem::new("Quit", true, None);

    let sep = |m: &Menu| m.append(&PredefinedMenuItem::separator()).map_err(|e| Error(e.to_string()));
    menu.append(&status).map_err(|e| Error(e.to_string()))?;
    sep(&menu)?;
    menu.append(&gmode).map_err(|e| Error(e.to_string()))?;
    for (_, item) in &profiles {
        menu.append(item).map_err(|e| Error(e.to_string()))?;
    }
    sep(&menu)?;
    menu.append(&autostart).map_err(|e| Error(e.to_string()))?;
    menu.append(&quit).map_err(|e| Error(e.to_string()))?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("nullware")
        .with_icon(icon(false))
        .build()
        .map_err(|e| Error(e.to_string()))?;

    let hk_mgr = GlobalHotKeyManager::new().map_err(|e| Error(e.to_string()))?;
    let hk = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyG);
    let _ = hk_mgr.register(hk); // Non-fatal if another app owns the combo.

    let mut ui = Ui { tray, status, gmode, profiles, autostart, quit, last_gmode: None };
    ui.refresh(&aw);
    let mut next_refresh = Instant::now() + REFRESH;

    loop {
        unsafe {
            // Sleep until a window message arrives or the refresh timer is due.
            let wait = next_refresh.saturating_duration_since(Instant::now()).as_millis() as u32;
            MsgWaitForMultipleObjects(None, false, wait, QS_ALLINPUT);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let mut changed = false;
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.id == hk.id() && ev.state == HotKeyState::Pressed {
                let _ = toggle_gmode(&aw);
                changed = true;
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == *ui.quit.id() {
                return Ok(());
            } else if ev.id == *ui.gmode.id() {
                let _ = toggle_gmode(&aw);
            } else if ev.id == *ui.autostart.id() {
                let want = !autostart_enabled();
                set_autostart(want);
                ui.autostart.set_checked(autostart_enabled());
            } else if let Some((p, _)) = ui.profiles.iter().find(|(_, i)| ev.id == *i.id()) {
                let _ = set_profile_remembering(&aw, *p);
            }
            changed = true;
        }

        if changed || Instant::now() >= next_refresh {
            ui.refresh(&aw);
            next_refresh = Instant::now() + REFRESH;
        }
    }
}
