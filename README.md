<p align="center">
  <img src="assets/banner.svg" alt="nullware" width="720">
</p>

<p align="center">
  <b>Alienware Command Center's useful bits in one 344 KB Rust binary.</b><br>
  G-mode · power profiles · live fan &amp; temperature readout · global hotkey
</p>

---

Dell's AWCC stack runs **~16 background processes and over 1 GB of RAM** (TechHub, telemetry
"subagents", analytics, data managers…) just to flip a G-mode switch. **nullware** talks to the
same firmware interface directly and idles at **~3 MB private memory** with no background polling
beyond a 3-second tooltip refresh.

| | Dell AWCC + TechHub | nullware |
|---|---|---|
| Processes | ~16 | 1 |
| RAM | ~1.3–2.5 GB | ~3 MB private |
| G-mode toggle | ✅ | ✅ (tray + <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>G</kbd>) |
| Power profiles | ✅ | ✅ Balanced · Performance · Quiet · Battery Saver |
| Fan RPM / temps | ✅ | ✅ |
| Telemetry | lots | none |
| RGB lighting | ✅ | ❌ (not yet) |
| Overclocking / custom fan curves | ✅ | ❌ deliberately |

## Install

Needs Windows 10/11 on an Alienware or Dell G-series laptop that exposes the
`root\WMI\AWCCWmiMethodFunction` interface. Tested on a **Dell G15 5530**.

```powershell
cargo build --release
```

Then run `nullware-tray.exe` (from `target\release`). It asks for admin rights; the firmware
interface only answers administrators. Right-click the tray icon → **Start at logon** registers a
logon task with highest privileges so you don't get a UAC prompt every boot.

> **Tip:** if your path is very long, Windows' 260-character limit can break linking. Set
> `CARGO_TARGET_DIR` to something short like `C:\t`.

## Use

**Tray:** the ∅ icon is **red when G-mode is on** and grey otherwise. Hover for profile, temps and
fan RPM; right-click to switch profiles.

**CLI** (`nullware.exe`, from an admin terminal):

```text
nullware status                  # profile, G-mode, fans, temps
nullware profiles                # what your firmware supports
nullware gmode [on|off|toggle]   # toggling off returns to your previous profile
nullware profile <balanced|performance|quiet|battery|gmode>
```

```text
Profile : G-mode
G-mode  : ON
CPU fan : 5106 RPM (max 4900, boost 100%)
GPU fan : 5080 RPM (max 4900, boost 100%)
CPU     : 35 C
GPU     : 27 C
Supports: Balanced, Performance, Battery Saver, Quiet, G-mode
```

## Getting rid of the Dell bloat

`scripts/` has the PowerShell used alongside nullware. All need an admin shell, back up what they
change and have a matching undo script:

| Script | What it does | Undo |
|---|---|---|
| `Trim-DellBloat.ps1` | Removes Dell's telemetry subagents (Analytics, Instrumentation, DataManager, Connected Service Delivery, MyDell, Dell Update, CoreServices) from TechHub's launch list and disables 2 Dell services. Keeps AWCC working. | `Restore-DellBloat.ps1` |
| `Disable-AWCC.ps1` | Turns off AWCC entirely by disabling the `DellTechHub` service, so nullware is in charge. | `Enable-AWCC.ps1` |

Don't run nullware and AWCC at the same time: they'll fight over the active profile.

## How it works

Everything goes through one ACPI-WMI class, `AWCCWmiMethodFunction` (Dell's internal
name: WMAX). Each method takes a single `u32` packed as `op | arg1<<8 | arg2<<16` and returns a `u32`.
Operation codes follow the Linux kernel's `alienware-wmi` driver:

| Method | Op | Meaning |
|---|---|---|
| `Thermal_Information` | `0x02` | system description (fan / sensor / profile counts) |
| | `0x03` | resource ID by index (fans, sensors, profiles) |
| | `0x04` / `0x05` | sensor °C / fan RPM |
| | `0x0B` | current profile |
| `Thermal_Control` | `0x01` | activate profile (`0xA0` Balanced, `0xA1` Performance, `0xA3` Quiet, `0xA5` Battery, `0xAB` G-mode) |
| `GameShiftStatus` | `0x01` / `0x02` | toggle / read G-mode flag |

Only **firmware-defined profiles** are ever selected, so the BIOS keeps enforcing its own thermal
limits. nullware never writes fan speeds and never calls any of the overclocking methods.

## Roadmap

- [ ] Keyboard RGB (USB HID `187C:0551`)
- [ ] Listen for the hardware G-mode key
- [ ] Prebuilt, signed releases

## Disclaimer

Not affiliated with, endorsed by or supported by Dell Technologies. "Alienware" and "Dell" are
trademarks of Dell Inc., used here only to describe compatibility. This tool talks to an
undocumented firmware interface: use at your own risk. Released under the [MIT License](LICENSE).
