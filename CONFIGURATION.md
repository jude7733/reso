# Configuration reference

Reso reads `config.toml` from its XDG configuration directory, normally `~/.config/reso/config.toml`. Missing keys use the defaults below. Run `reso config` to see the resolved paths and effective non-secret settings; it never prints credential values.

## General settings

| Key | Default | Meaning and validation |
| --- | --- | --- |
| `socket_path` | `$XDG_RUNTIME_DIR/reso-mpv.sock`, or the system temporary directory fallback | MPV IPC socket path. On Unix it must be a printable path of at most 107 bytes. |
| `record_dir` | User Music directory plus `Radio` (usually `~/Music/Radio`) | Destination for recordings. Must be a printable path of at most 4095 bytes. |
| `default_station_id` | `rp-main` | Station selected at startup. Set to `""` in the Settings tab to clear it. Otherwise it must contain 1–256 printable characters. |
| `reconnect_streams` | `true` | Reconnect after a stream disconnects. |
| `reconnect_max_delay_secs` | `30` | Maximum reconnect backoff, from 1 through 300 seconds. |
| `credentials_in_keyring` | Managed by Reso | Reso sets this based on whether Secret Service storage succeeds. Do not edit it manually. |

## `[ui]`

| Key | Default | Accepted values or meaning |
| --- | --- | --- |
| `show_visualizer` | `true` | Show the spectrum visualizer. |
| `show_audio_path` | `true` | Show the dashboard audio-path strip. The `i` shortcut toggles it. |
| `reduced_motion` | `false` | Reduce visualizer animation frequency. |
| `cover_mode` | `"auto"` | `"auto"`, `"kitty"`, `"sixel"`, `"halfblocks"`, or `"off"`. `off` avoids terminal image protocols. |
| `theme` | `"audiophile_dark"` | `"audiophile_dark"`, `"cyberpunk"`, `"monochrome"`, `"high_contrast"`, or `"wal"`. |
| `theme_path` | unset | Optional theme file, 1–4096 printable characters. With `theme = "wal"`, an unset path uses `~/.cache/wal/colors.json`. |
| `theme_auto_reload` | `true` | Watch the selected theme file for changes. |
| `theme_reload_interval_secs` | `5` | Poll interval, from 1 through 3600 seconds. |
| `default_sort_mode` | `"favorites"` | `"default"`, `"favorites"`, `"quality"`, `"name_asc"`, `"name_desc"`, `"codec"`, or `"tags"`. Aliases `favoritesfirst`, `fav`, `qualitydesc`, `hires`, `name`, `az`, `za`, and `tag` are also accepted. |
| `station_filter_presets` | `[]` | Saved `{ name, query }` filters. Up to 50; names must be unique and 1–50 characters, queries 1–256 characters. |
| `station_collections` | `[]` | Saved `{ name, station_ids }` groups. Up to 50; names must be unique and 1–50 characters; each collection can contain up to 10,000 unique station IDs. |

Theme files may be JSON or TOML. `assets/wal/reso.toml` is the TOML template for a semantic pywal palette.

## `[notifications]`

All values are booleans. Desktop notifications use the session D-Bus service.

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | Master notification switch. |
| `track_changes` | `true` | Notify when track metadata changes. |
| `errors` | `true` | Notify about playback errors. |
| `recording` | `false` | Notify when recording starts or finishes. |
| `sleep_timer` | `false` | Notify when the sleep timer completes. |

## `[lastfm]` and `[listenbrainz]`

| Table | Key | Default | Meaning |
| --- | --- | --- | --- |
| `[lastfm]` | `enabled` | `false` | Enable Last.fm scrobbling. |
| `[lastfm]` | `username` | unset | Last.fm account name. |
| `[lastfm]` | `api_key`, `api_secret`, `session_key` | unset | Last.fm credentials. |
| `[listenbrainz]` | `enabled` | `false` | Enable ListenBrainz scrobbling. |
| `[listenbrainz]` | `user_token` | unset | ListenBrainz user token. |

When `secret-tool` and a Secret Service are available, saving settings stores credentials in the OS keyring. Otherwise, Reso stores them in `config.toml` with user-only Unix permissions. `reso config` reports which storage method is active but does not display secrets.

## Validation and example

Configuration is validated when loaded and before it is saved. Invalid paths, unsupported modes, malformed presets, duplicate collection entries, and values outside the documented bounds produce an error instead of being written.

```toml
default_station_id = "rp-main"
reconnect_streams = true
reconnect_max_delay_secs = 30

[ui]
theme = "audiophile_dark"
cover_mode = "auto"
theme_auto_reload = true
theme_reload_interval_secs = 5
default_sort_mode = "favorites"

[notifications]
enabled = true
track_changes = true
errors = true
recording = false
sleep_timer = false

[lastfm]
enabled = false

[listenbrainz]
enabled = false
```
