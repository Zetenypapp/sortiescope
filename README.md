# Sortiescope

A free flight recorder, live display and replay for **DCS World** on Windows. It works without Tacview.

![Dashboard](assets/pictures/dash.png)

## What it does

- **Record**: every flight records by itself while you fly.
- **Fly**: a dashboard you build yourself, maps, threat map, sensors, MFDs, weapons, fuel, route and spoken callouts, live or from a recording.
- **HARM codes**: which numbers to type for the radars around you, with the three tables of the F-16C.
- **Tablet**: the same screens on a tablet or phone in your home network.
- **Review**: 3D replay, analysis of a fight, missile defence, controls and landings.
- **Cinema**: turns a flight into a video.

Tacview files can be opened and written.

| | |
|---|---|
| ![Threat map](assets/pictures/threats.png) | ![HARM](assets/pictures/harm.png) |
| ![3D view](assets/pictures/world.png) | ![Analysis](assets/pictures/analysis.png) |

The pictures show the made-up sample flight that comes with the app.

## Get it

1. Download the setup from [Releases](https://github.com/Zetenypapp/sortiescope/releases/latest) and run it.
2. On the Record page, press **Add to DCS**, then restart DCS. This adds one line to your `Export.lua` and keeps a backup, so SRS, Tacview and other tools keep working.
3. Fly.

The setup isn't signed, so Windows may show "Windows protected your PC" the first time. Choose More info, then Run anyway.

## Good to know

- This is a very early version. Only the F/A-18C and F-16C have been flown with it so far, and many pages have only been tested on recordings.
- Servers can block parts of the data. Sortiescope shows what the server allows.
- Numbers about other aircraft, like their G, are calculated from their movement.
- In the F-16C the locked target, radar mode and selected weapon aren't shown yet.
- No account, no upload, no tracking. Recordings are in `Saved Games\Sortiescope`, settings in `%APPDATA%\Sortiescope`.

## Something is wrong?

In Settings, under Help and logs, turn on **Advanced logging** and try it again. Then press **Save support file** and send that file. It holds the logs, your settings and the lines about Sortiescope from the DCS log. Your Windows user name and the tablet code are left out.

## Build it yourself

With [Rust](https://rustup.rs) installed: `cargo build --release`. Tests: `cargo test`, and `python dcs/test.py` for the DCS scripts. The setup also needs [NSIS](https://nsis.sourceforge.io): `bash setup/build.sh`.

## Licence

[MIT](LICENSE). What it is built from is in [THIRD-PARTY.txt](THIRD-PARTY.txt). Map data: ETOPO 2022 (NOAA), Natural Earth and OurAirports, all public domain.

Sortiescope is not affiliated with or endorsed by Eagle Dynamics.
