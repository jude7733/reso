# reso

**Lossless Audiophile Internet Radio Player & Bit-Perfect PipeWire Inspector for Linux**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Language](https://img.shields.io/badge/Language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Audio Server](https://img.shields.io/badge/Audio-PipeWire%20%2F%20ALSA-green.svg)](https://pipewire.org/)
[![UI](https://img.shields.io/badge/TUI-Ratatui-purple.svg)](https://ratatui.rs/)

`reso` is a high-performance terminal internet radio player and audio stream inspector written in **Rust**. Built for Linux audiophiles, Hi-Fi enthusiasts, and power users, it guarantees bit-perfect lossless playback across PipeWire and ALSA audio pipelines, dynamically matching native stream sample rates to your hardware DAC without software resampling, bit truncation, or DSP degradation.

```text
┌────────────────────────┐      ┌─────────────────────────┐      ┌───────────────────────┐      ┌──────────────────────┐
│  Stream (FLAC / Hi-Res)│ ───► │  MPV Decoder (Lossless) │ ───► │ PipeWire Dynamic Graph│ ───► │ ALSA / Hardware DAC  │
│  44.1 / 48 / 96 / 192k │      │  Bit-Exact Unity Volume │      │ Native Clock Matching │      │ Exact Hardware Rate  │
└────────────────────────┘      └─────────────────────────┘      └───────────────────────┘      └──────────────────────┘
```

---

## Key Features

- **Bit-Perfect Audio Pipeline**:
  - Unaltered 16/24/32-bit PCM delivery from lossless streams (FLAC, WAV, Hi-Res).
  - Decoder volume is locked to 100% unity gain to prevent dynamic range compression and bit-depth quantization errors, delegating volume adjustments directly to hardware via PipeWire (`wpctl`).
- **3-Stage Audiophile Inspector (`reso inspect`)**:
  1. **Source / Decoder Stage**: Real-time inspection of active decoder codec, sample rate, bit depth, channel configuration, and bitrate via Unix domain socket JSON-IPC.
  2. **PipeWire Graph Stage**: Parses `pw-dump` to determine active sink clock rates, stream graph configurations, and verify bit-exact rate matching.
  3. **ALSA / Hardware Stage**: Reads `/proc/asound/card<X>/pcm0p/sub0/hw_params` and `/proc/asound/card<X>/stream0` to verify physical USB DAC clock rates and capability profiles.
- **Resampling Culprit Detection**:
  - Automatically identifies background applications or streams locking the audio graph at a conflicting clock rate (e.g., `"Resampling active: Firefox (PID 84229) is locking graph at 48.0 kHz"`).
- **DSP Filter Guard**:
  - Detects active software filters, equalizers, or effect chains (such as EasyEffects or LSP) and reports whether the audio path is bit-exact.
- **Rich Terminal User Interface (`ratatui`)**:
  - Full-screen dashboard featuring station catalogs, favorites, search, stream diagnostics, and liked tracks history.
  - Album cover art rendering via Kitty graphics and Sixel protocols (`ratatui-image`) with graceful stylized fallback.
  - Real-time animated Unicode spectrum visualizer.
- **Lossless Stream Recording (`reso record` / `r`)**:
  - Uses direct stream dumping to record lossless FLAC radio streams into `~/Music/Radio/` tagged with live ICY and station metadata.
- **Desktop & MPRIS2 Integration**:
  - Full D-Bus MPRIS2 server (`org.mpris.MediaPlayer2.reso`) for native Waybar, Polybar, KDE, GNOME, Sway, Hyprland, and media key control (`playerctl`).
- **Station Discovery & Rich Metadata**:
  - Live station discovery via `radio-browser.info` (`reso search --codec FLAC "jazz"`).
  - Rich metadata polling for services like Radio Paradise (high-res cover art, upcoming tracks, time remaining).
- **Scrobbling & Track Bookmarking**:
  - Integrated Last.fm and ListenBrainz scrobbler adhering to the standard 50% / 4-minute playback threshold rule.
  - Instant track bookmarking to `~/.config/reso/liked_tracks.toml` (`l` key) and clipboard copy (`c` key via Wayland `wl-copy` / X11).
  - Liking the playing track also marks it as loved on Last.fm when Last.fm is enabled and authenticated.

---

## Curated Lossless & Hi-Res Default Catalog

`reso` comes out of the box with over 35+ verified, multi-genre audiophile lossless FLAC and high-fidelity streams:

| ID | Station | Format / Rate | Genre / Description |
| :--- | :--- | :--- | :--- |
| `rp-main` | Radio Paradise (Main Mix) | **FLAC** (16-bit / 44.1 kHz) | Eclectic DJ-curated mix |
| `rp-mellow` | Radio Paradise (Mellow Mix) | **FLAC** (16-bit / 44.1 kHz) | Mellow / Acoustic |
| `rp-rock` | Radio Paradise (Rock Mix) | **FLAC** (16-bit / 44.1 kHz) | Classic & Alternative Rock |
| `rp-world` | Radio Paradise (World / Eclectic) | **FLAC** (16-bit / 44.1 kHz) | World & Global Groove |
| `czech-d-dur` | Czech Radio D-Dur | **FLAC** (24-bit / 48.0 kHz) | Hi-Res Classical (CESNET) |
| `czech-jazz` | Czech Radio Jazz | **FLAC** (24-bit / 48.0 kHz) | Hi-Res Jazz (CESNET) |
| `czech-vltava` | Czech Radio Vltava | **FLAC** (24-bit / 48.0 kHz) | Classical, Culture & Arts |
| `czech-wave` | Czech Radio Wave | **FLAC** (24-bit / 48.0 kHz) | Indie, Alternative & Youth Culture |
| `sector-space` | Sector Radio (Space) | **FLAC** (16-bit / 44.1 kHz) | Ambient & Space Electronic |
| `sector-nota` | Sector Radio (Nota) | **FLAC** (16-bit / 44.1 kHz) | Classical Works |
| `sector-80s` | Sector Radio (Geny) | **FLAC** (16-bit / 44.1 kHz) | 1980s Retro Hits |
| `sector-10s` | Sector Radio (Zed) | **FLAC** (16-bit / 44.1 kHz) | 2010s Electronic & Pop |
| `sector-jazz` | Sector Radio (Jazz Hi-Res) | **FLAC** (24-bit / 96.0 kHz) | 96 kHz Audiophile Jazz |
| `radio-calico` | Radio Calico | **FLAC** (24-bit / 48.0 kHz) | Hi-Res Rock, Pop & Audiophile |
| `le-bon-mix` | Le Bon Mix | **FLAC** (16-bit / 44.1 kHz) | Eclectic High-Fidelity Broadcast |
| `blues-flac` | Radio BluesFlac | **FLAC** (16-bit / 44.1 kHz) | Audiophile Blues & Roots |
| `naim-radio` | Naim Radio | **FLAC** (16-bit / 44.1 kHz) | Naim Audiophile Catalog |
| `naim-jazz` | Naim Jazz | **FLAC** (16-bit / 44.1 kHz) | Naim Jazz Recordings |
| `naim-classical` | Naim Classical | **FLAC** (16-bit / 44.1 kHz) | Naim Classical Recordings |
| `sveriges-p2` | Sveriges Radio P2 | **FLAC** (24-bit / 48.0 kHz) | Swedish Public Classical |
| `rondo-klasu-pro` | Rondo Klasu Pro | **FLAC** (16-bit / 44.1 kHz) | Finnish Classical Full Works |
| `smoothjazz-pl` | SmoothJazz.com.pl | **FLAC** (16-bit / 44.1 kHz) | Smooth Jazz & Contemporary |
| `hionline-pop` | Hi On Line Radio | **FLAC** (16-bit / 44.1 kHz) | Audiophile Pop Masterings |
| `dance-wave-flac` | Dance Wave | **FLAC** (16-bit / 44.1 kHz) | High-Energy Electronic & Dance |
| `dance-wave-retro`| Dance Wave Retro | **FLAC** (16-bit / 44.1 kHz) | 90s Eurodance & Oldies |
| `radio-bias` | Radio Bias | **FLAC** (24-bit / 48.0 kHz) | 80s, New Wave & Italo Disco |
| `radio-sputnik` | Radio Sputnik | **FLAC** (16-bit / 44.1 kHz) | Underground House & Techno |
| `sanctuary-electro`| Sanctuary Radio | **FLAC** (16-bit / 44.1 kHz) | Dark Electro & Industrial |
| `sanctuary-80s` | Sanctuary Radio | **FLAC** (16-bit / 44.1 kHz) | 80s Alternative & New Wave |
| `pure-lounge` | Pure Lounge Radio | **FLAC** (16-bit / 44.1 kHz) | Downtempo & Lounge |
| `pure-classix` | PureClassix Radio | **FLAC** (16-bit / 44.1 kHz) | 60s, 70s & 80s Oldies Hits |
| `fip-paris` | FIP Radio Paris | **AAC** (48.0 kHz HiFi) | French Eclectic & Jazz |
| `fip-jazz` | FIP Jazz | **AAC** (48.0 kHz HiFi) | All-day Jazz Broadcast |
| `fip-groove` | FIP Groove | **AAC** (48.0 kHz HiFi) | Funk, Soul, Disco & Groove |
| `france-musique` | France Musique | **AAC** (48.0 kHz HiFi) | French Public Classical & Concerts |
| `somafm-groovesalad`| SomaFM Groove Salad | **MP3** (256 kbps) | Ambient / Downtempo Grooves |
| `somafm-dronezone` | SomaFM Drone Zone | **MP3** (256 kbps) | Deep Ambient & Drone |
| `somafm-defcon` | SomaFM DEF CON Radio | **MP3** (256 kbps) | Underground Hacker Electronica |
| `kexp-seattle` | KEXP 90.3 Seattle | **AAC** (160 kbps) | Indie Rock, Alternative & Local |
| `nts-1` | NTS Radio (Channel 1) | **MP3** (192 kbps) | London Underground Electronic |

---

## Architecture & Subsystems

```text
┌────────────────────────────────────────────────────────────────────────┐
│                          CLI & TUI Layer                               │
│ (Clap CLI, Ratatui Dashboard, Kitty/Sixel Art, Spectrum Visualizer)    │
└──────┬────────────────────┬──────────────────────┬──────────────┬──────┘
       │                    │                      │              │
┌──────▼──────┐     ┌───────▼───────┐     ┌────────▼───────┐ ┌────▼────┐
│   Station   │     │    MPV IPC    │     │ Audio Inspector│ │ Desktop │
│   Manager   │     │ (Play, Record)│     │(ALSA, PipeWire)│ │(MPRIS2) │
└──────┬──────┘     └───────┬───────┘     └────────┬───────┘ └─────────┘
       │                    │                      │
┌──────▼────────────────────▼──────────────────────▼───────────────────┐
│     Ecosystem Integrations (Radio-Browser API, RP JSON, Scrobbler)   │
└──────────────────────────────────────────────────────────────────────┘
```

---

## Installation & Requirements

### System Dependencies

`reso` requires `mpv` (compiled with IPC support), `pipewire`, `wireplumber`, and ALSA development libraries.

#### Arch Linux
```bash
sudo pacman -S --needed base-devel rust cargo mpv pipewire wireplumber
```

#### Debian / Ubuntu
```bash
sudo apt update
sudo apt install -y build-essential cargo mpv pipewire wireplumber libasound2-dev libdbus-1-dev
```

#### Fedora
```bash
sudo dnf install -y @development-tools cargo mpv pipewire wireplumber alsa-lib-devel dbus-devel
```

### Build from Source

```bash
# Clone the repository
git clone https://github.com/your-username/reso.git
cd reso

# Build release binary
cargo build --release

# Install to system PATH
sudo install -Dm755 target/release/reso /usr/local/bin/reso
```

---

## PipeWire Multi-Rate Audiophile Configuration

To allow PipeWire to dynamically switch hardware sample rates to match native 44.1 kHz, 48 kHz, 88.2 kHz, 96 kHz, and 192 kHz lossless streams without software resampling:

1. Create or edit `~/.config/pipewire/pipewire.conf.d/10-rates.conf`:
```conf
context.properties = {
    default.clock.rate          = 48000
    default.clock.allowed-rates = [ 44100 48000 88200 96000 192000 ]
}
```

2. Restart the PipeWire user services:
```bash
systemctl --user restart pipewire wireplumber
```

---

## CLI Commands Reference

| Command | Description | Example |
| :--- | :--- | :--- |
| `reso` | Launch interactive full-screen TUI dashboard (default) | `reso` |
| `reso list` | List all configured stations | `reso list --favorites` |
| `reso restore-stations` | Restore bundled stations hidden from the catalog | `reso restore-stations` |
| `reso import <file.m3u|file.pls>` | Import and merge stations from a playlist | `reso import favorites.m3u` |
| `reso export <file.m3u|file.pls>` | Export the configured station catalog | `reso export stations.pls` |
| `reso check` | Check station endpoint reachability with bounded HTTP requests | `reso check` |
| `reso play <id/name/url>` | Play a station with optional sleep timer | `reso play rp-main --sleep 45m` |
| `reso pause` / `resume` / `toggle` | Control active playback state | `reso toggle` |
| `reso stop` | Stop active playback | `reso stop` |
| `reso next` / `prev` | Cycle stations in catalog | `reso next` |
| `reso current` | Display current track metadata and audio specifications | `reso current --json` |
| `reso search <query>` | Discover lossless stations from Radio-Browser | `reso search classical --codec FLAC --add` |
| `reso inspect` | Run 3-stage Audiophile Pipeline Inspector | `reso inspect` |
| `reso record [action]` | Manage lossless stream recording | `reso record start` / `stop` / `status` |
| `reso like` | Bookmark current track to `liked_tracks.toml` | `reso like` |
| `reso copy` | Copy `Artist - Title` to system clipboard | `reso copy` |
| `reso volume [action]` | Hardware volume control via `wpctl` | `reso volume up` / `reso volume 40%` |
| `reso config` | Show resolved config paths, UI/theme settings, notification preferences, reconnect policy, and credential storage without printing secrets | `reso config` |
| `reso daemon` | Run headless background daemon with MPRIS2 | `reso daemon` |

---

## TUI Interactive Keybindings

When running the interactive TUI (`reso`):

| Key | Action |
| :--- | :--- |
| `Space` | Toggle Play / Pause |
| `Enter` | Play selected station or search result |
| `s` | Stop playback |
| `n` / `p` | Skip to Next / Previous station |
| `a` | Add a station or add the selected search result to the catalog |
| `e` | Edit the selected station |
| `d` / `x` | Remove a station or liked track (bundled stations can be restored with `U`) |
| `f` (Stations tab) | Toggle Favorite status on selected station |
| `S` (Stations tab) | Cycle station sorting mode |
| `i` | Show or hide the dashboard audio-path diagnostic strip |
| `C` (Stations tab) | Manage named station collections |
| `P` | Manage saved station filter presets |
| `H` | Check station endpoints in the background |
| `R` | Refresh current Radio-Browser search results |
| `U` | Restore hidden bundled stations |
| `r` | Toggle Lossless Stream Recording (`~/Music/Radio/`) |
| `l` | Bookmark track to `~/.config/reso/liked_tracks.toml` |
| `y` / `c` | Copy station URL / current track information |
| `+` / `-` | Increase / Decrease Hardware Volume (`wpctl`) |
| `m` | Toggle Hardware Mute (`wpctl`) |
| `/` | Filter the Stations catalog, or focus Radio-Browser search from another view |
| `Ctrl+P` / `Ctrl+K` | Open searchable command palette |
| `1` | Switch to **Stations Catalog** view |
| `2` | Switch to **Radio-Browser Search** view |
| `3` | Switch to **Audiophile Inspector & DAC Matrix** view |
| `4` | Switch to **Liked Tracks History** view |
| `5` | Switch to **Settings & Preferences** view |
| `Tab` / `BackTab` | Cycle between views |
| `?` | Toggle Help & Shortcuts overlay |
| `q` / `Esc` | Quit `reso` |

In the Stations view, enter a filter with `/`. Terms match station names, codecs, and tags; use `name:`, `codec:`, or `tag:` to target a field. Multiple terms combine, for example `tag:lossless codec:flac`. Press `P` to save the current filter, apply a saved preset, or delete one. Presets are stored in `config.toml`.

Press `C` on a selected station to manage named collections. Use `n` to create a collection containing that station, `a` or `x` to add or remove it from the highlighted collection, `Enter` to filter the catalog to a collection, and `d` to delete a collection. Collections are stored in `config.toml` and can be combined with station search filters.

---

## Audiophile Pipeline Diagnostics Example

Run `reso inspect` at any time to verify bit-perfect signal flow:

```text
=================================================================
               RESO AUDIOPHILE PIPELINE INSPECTOR                
=================================================================

1. STREAM SOURCE (MPV DECODER)
   Codec:        FLAC
   Sample Rate:  44.1 kHz
   Bit Depth:    24-bit
   Channels:     2
   MPV Volume:   100.0% (Bit-perfect unity gain)

2. PIPEWIRE AUDIO GRAPH
   Sink Node:    High-Resolution Audio DAC [alsa_output.usb-Audio_DAC.analog-stereo]
   Sink Rate:    44.1 kHz
   Sink Format:  S24LE
   Allowed Rates: [44100, 48000, 88200, 96000, 192000]
   DSP Filters:  None (Bit-exact path)

3. HARDWARE DAC / ALSA
   DAC Device:   USB-Audio - High-Resolution Audio DAC (usb-0000:00:14.0-1)
   ALSA Status:  Active (Running)
   HW Rate:      44.1 kHz
   HW Format:    S24_3LE
   Buffer Size:  32768 periods
   DAC Supported Rates:  [44100, 48000, 88200, 96000, 192000]
   DAC Supported Depths: [16, 24, 32] bits

=================================================================
 STATUS: [ PASS ] ✓ BIT-PERFECT DIRECT PLAYBACK
 Native source rate matches PipeWire sink and hardware DAC clocks.
=================================================================
```

---

## Desktop & Status Bar Integration

`reso` exposes a full MPRIS2 interface on D-Bus (`org.mpris.MediaPlayer2.reso`).

### Optional systemd user service

The installer places a desktop launcher in the application menu and resolves the installed binary path, including when the desktop session has a restricted `PATH`. For a user-local install, the optional daemon unit can be installed with:

```bash
mkdir -p ~/.config/systemd/user
cp contrib/reso.service ~/.config/systemd/user/reso.service
systemctl --user daemon-reload
systemctl --user enable --now reso.service
```

Check it with `systemctl --user status reso.service`; disable it with `systemctl --user disable --now reso.service`. The supplied unit targets `~/.local/bin/reso`; edit `ExecStart` if the binary is installed elsewhere. The desktop launcher starts the interactive TUI, while the service exposes MPRIS in the background.

The TUI and daemon use a per-socket process lock and cannot own the playback session simultaneously. CLI control commands can still connect to the active MPV socket.

### Control via `playerctl`
```bash
playerctl --player=reso play-pause
playerctl --player=reso next
playerctl --player=reso metadata --format "{{ artist }} - {{ title }} [{{ album }}]"
```

### Waybar Module Example
Add the following to `~/.config/waybar/config`:
```json
"custom/reso": {
    "format": "📻 {}",
    "exec": "playerctl --player=reso metadata --format '{{ artist }} - {{ title }}' --follow 2>/dev/null",
    "on-click": "playerctl --player=reso play-pause",
    "on-click-right": "reso toggle",
    "on-scroll-up": "wpctl set-volume @DEFAULT_AUDIO_SINK@ 2%+",
    "on-scroll-down": "wpctl set-volume @DEFAULT_AUDIO_SINK@ 2%-"
}
```

---

## Configuration & File Locations

See the [configuration reference](CONFIGURATION.md) for every supported key, default, and validation bound.

All user configuration, catalogs, and logs reside in standard XDG paths:

Reso restricts its configuration directory to user-only access. When the Secret Service (`secret-tool`) is available, saving settings stores Last.fm and ListenBrainz credentials in the OS keyring; otherwise it retains them in `config.toml` with user-only Unix permissions. Saving settings migrates existing file-based credentials when keyring storage succeeds.

- `~/.config/reso/config.toml`: General settings, IPC socket configuration, UI theme, and Last.fm/ListenBrainz credentials.
- `~/.config/reso/stations.toml`: Station catalog and custom user stream definitions.
- `~/.config/reso/liked_tracks.toml`: Structured catalog of bookmarked tracks and station metadata (legacy Markdown files are migrated on load).
- `~/Music/Radio/`: Default destination directory for lossless stream recordings (`.flac`).

Desktop notifications use the session D-Bus notification service and are optional. Configure them in `~/.config/reso/config.toml`:

```toml
reconnect_streams = true
reconnect_max_delay_secs = 30

[ui]
theme_reload_interval_secs = 5 # Accepted range: 1-3600 seconds

[notifications]
enabled = true
track_changes = true
errors = true
recording = false
sleep_timer = false
```

Set `ui.cover_mode = "off"` to disable terminal image protocols and show the now-playing details without cover art. The Settings tab can also select automatic detection, Kitty, Sixel, or half-block rendering.

Configuration is validated on load and before saving. Reload intervals must be 1–3600 seconds; on Unix, the MPV socket path must fit within the 107-byte socket-path limit. Invalid settings are reported in the Settings tab and are not written.

---

## Pywal-16 Dynamic Theming Integration

Reso supports dynamic wallpaper color theming via [pywal](https://github.com/dylanaraps/pywal) and [pywal16](https://github.com/eylles/pywal16) with in-memory live reloading (no audio playback interruption!).

### Option A: Zero-Config Mode (Direct `colors.json`)

Set `theme = "wal"` in `~/.config/reso/config.toml`:

Built-in themes include `audiophile_dark`, `cyberpunk`, `monochrome`, and `high_contrast`. The high-contrast preset uses a black background with bright foreground, accent, and status colors.

Station rows spell out playback state (`PLAY`, `PAUSE`, `STOP`) and favorites (`FAV`) so those states remain clear without relying on playback or star glyphs.

```toml
[ui]
theme = "wal"                  # Reads ~/.cache/wal/colors.json directly
theme_auto_reload = true       # Automatically checks for wallpaper updates
theme_reload_interval_secs = 5 # Check interval (default: 5 seconds)
```

Whenever you run `wal -i <image>`, Reso will automatically detect the updated palette within 5 seconds and hot-reload the UI.

### Option B: Custom Pywal Template

For granular control over semantic UI roles:

1. Copy the template from `assets/wal/reso.toml`:
   ```bash
   mkdir -p ~/.config/wal/templates
   cp assets/wal/reso.toml ~/.config/wal/templates/reso.toml
   ```
2. Generate your palette:
   ```bash
   wal -i /path/to/wallpaper.jpg
   ```
3. Point Reso to the generated template output in `~/.config/reso/config.toml`:
   ```toml
   [ui]
   theme = "wal"
   theme_path = "~/.cache/wal/reso.toml"
   theme_auto_reload = true
   theme_reload_interval_secs = 5
   ```

---

## License

This project is licensed under the [MIT License](LICENSE).
