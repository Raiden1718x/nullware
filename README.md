<p align="center">
  <img src="assets/banner.svg" alt="nullware" width="720">
</p>

<p align="center">
  <b>Alienware Command Center's useful bits in one 344 KB Rust binary.</b><br>
  G-mode · power profiles · keyboard RGB · live fan &amp; temperature readout · global hotkey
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
| Keyboard RGB | ✅ | ✅ 4-zone colors + brightness, saved to the controller |
| Overclocking / custom fan curves | ✅ | ❌ deliberately |

## Install

Needs Windows 10/11 on an Alienware or Dell G-series laptop that exposes the
`root\WMI\AWCCWmiMethodFunction` interface. Tested on a **Dell G15 5530**.

1. Download the latest `nullware-*-windows-x64.zip` from
   [**Releases**](https://github.com/Raiden1718x/nullware/releases/latest) and unzip it to
   **`C:\Program Files\nullware`** (this needs admin rights, which is the point: see Security).
2. Double-click **`nullware-tray.exe`** and accept the UAC prompt (the firmware interface only
   answers administrators). The ∅ icon appears next to the clock; check the `^` overflow area if
   you don't see it.
3. Right-click the icon → **Start at logon** so it launches with Windows without a UAC prompt.
   nullware only allows this when it's running from Program Files.
4. Optional: close or disable AWCC so the two don't fight (`scripts\Disable-AWCC.ps1`).

> The binaries aren't code-signed, so Windows SmartScreen may say "Windows protected your PC".
> Click **More info → Run anyway**, or build it yourself (below). Each release lists SHA-256
> hashes so you can check the download.

### Build from source

```powershell
cargo build --release
```

The binaries land in `target\release`. If your path is very long, Windows' 260-character limit can
break linking: set `CARGO_TARGET_DIR` to something short like `C:\t`.

## Use

**Tray:** the ∅ icon is **red when G-mode is on** and grey otherwise. Hover for profile, temps and
fan RPM; right-click to switch profiles or pick a keyboard color / brightness under **Keyboard**.
Keyboard colors chosen from the tray are saved to the lighting controller itself, so they stay
after a reboot even if nullware isn't running.

**CLI** (`nullware.exe`, from an admin terminal):

```text
nullware status                  # profile, G-mode, fans, temps
nullware profiles                # what your firmware supports
nullware gmode [on|off|toggle]   # toggling off returns to your previous profile
nullware profile <balanced|performance|quiet|battery|gmode>

nullware rgb info                       # controller firmware + zone count
nullware rgb <color>                    # whole keyboard: red, #ff2d55, 255,45,85, nullware, off …
nullware rgb red orange green blue      # one color per zone (cycled if fewer than zones)
nullware rgb <colors…> --save           # also store as the power-on default
nullware rgb brightness <0-100>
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

### Keyboard lighting

The G15's keyboard backlight is a separate USB HID device, `187C:0551` ("AW-ELC", AlienFX
APIv4, 4 zones). It exposes **no feature reports**: commands are 34-byte *output* reports
(`00 03 <cmd> …`) and replies come back as 34-byte input reports. Command IDs follow what the
alienfx-tools and OpenRGB projects documented:

| Cmd | Meaning |
|---|---|
| `0x20` | report (`00` firmware, `02` config → platform ID + zone count) |
| `0x21` | animation control: new / finish+play / finish+save / remove / set default / set startup |
| `0x23` | select zones |
| `0x24` | add action (mode `00` = static color, duration, tempo, R, G, B) |
| `0x26` | dim percentage for a set of zones |

A static color is an "animation": *new → (select zone → add color action) × zones → finish+play*.
`--save` writes the same into slot `0x61` and marks it as default + startup.

Only **firmware-defined profiles** are ever selected, so the BIOS keeps enforcing its own thermal
limits. nullware never writes fan speeds and never calls any of the overclocking methods.

## Security

- **Start at logon is restricted to Program Files.** The logon task runs nullware elevated with
  no UAC prompt. If the exe sat in a user-writable folder (Downloads, Desktop, `C:\Tools`), any
  program running as you could swap it and get silent admin at next logon, so nullware refuses to
  create the task unless it lives under `Program Files`.
- **State lives in `HKLM\SOFTWARE\nullware`**, which only admins can write, rather than a file in
  `ProgramData` that a normal user could pre-create as a link.
- **No network access, no telemetry, nothing written outside that registry key** (plus the logon
  task if you enable it).
- Release binaries are built with `--remap-path-prefix`, so they don't embed the build machine's
  user paths.
- The `scripts/` back up and restore registry keys and service settings. Keep them, and their
  `DellTrimBackup` folder, somewhere only admins can write before running them elevated.

## Roadmap

- [x] Keyboard RGB (USB HID `187C:0551`)
- [ ] Keyboard effects (breathing, spectrum, wave)
- [ ] Listen for the hardware G-mode key
- [ ] Prebuilt, signed releases

## Disclaimer

Not affiliated with, endorsed by or supported by Dell Technologies. "Alienware" and "Dell" are
trademarks of Dell Inc., used here only to describe compatibility. This tool talks to an
undocumented firmware interface: use at your own risk. Released under the [MIT License](LICENSE).
