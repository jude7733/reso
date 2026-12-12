//! Configuration, station catalog, and liked tracks persistence for `reso`.
//!
//! Manages runtime state stored in `~/.config/reso/`:
//! - `config.toml`: Application preferences and credentials.
//! - `stations.toml`: Mutable radio playlist & channels catalog.
//! - `liked_tracks.toml`: Structured catalog of liked / bookmarked tracks.

use crate::error::{ResoError, Result};
use crate::util::{config_dir, default_record_dir, default_socket_path};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn set_private_permissions(path: &std::path::Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

fn keyring_lookup(key: &str) -> Option<String> {
    let output = Command::new("secret-tool")
        .args(["lookup", "application", "reso", "key", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_string();
    (!value.is_empty()).then_some(value)
}

fn keyring_store(key: &str, value: Option<&str>) -> bool {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        let Ok(mut child) = Command::new("secret-tool")
            .args([
                "store",
                "--label=Reso scrobbling credentials",
                "application",
                "reso",
                "key",
                key,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let Some(mut stdin) = child.stdin.take() else {
            let _ = child.kill();
            return false;
        };
        if stdin.write_all(value.as_bytes()).is_err() {
            let _ = child.kill();
            return false;
        }
        drop(stdin);
        return child.wait().is_ok_and(|status| status.success());
    }
    Command::new("secret-tool")
        .args(["clear", "application", "reso", "key", key])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn hydrate_keyring_credentials(config: &mut AppConfig) {
    if !config.credentials_in_keyring {
        return;
    }
    if let Some(value) = keyring_lookup("lastfm_api_key") {
        config.lastfm.api_key = Some(value);
    }
    if let Some(value) = keyring_lookup("lastfm_api_secret") {
        config.lastfm.api_secret = Some(value);
    }
    if let Some(value) = keyring_lookup("lastfm_session_key") {
        config.lastfm.session_key = Some(value);
    }
    if let Some(value) = keyring_lookup("listenbrainz_user_token") {
        config.listenbrainz.user_token = Some(value);
    }
}

/// Application settings loaded from `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// MPV Unix domain socket path.
    #[serde(default = "default_socket_path")]
    pub socket_path: PathBuf,

    /// Directory where lossless stream recordings are stored.
    #[serde(default = "default_record_dir")]
    pub record_dir: PathBuf,

    /// UI preferences.
    #[serde(default)]
    pub ui: UiConfig,

    /// Last.fm scrobbling configuration.
    #[serde(default)]
    pub lastfm: LastFmConfig,

    /// ListenBrainz scrobbling configuration.
    #[serde(default)]
    pub listenbrainz: ListenBrainzConfig,

    #[serde(default)]
    pub credentials_in_keyring: bool,

    #[serde(default)]
    pub notifications: DesktopNotificationsConfig,

    #[serde(default = "default_true")]
    pub reconnect_streams: bool,

    #[serde(default = "default_reconnect_delay")]
    pub reconnect_max_delay_secs: u32,

    /// Default station ID to play on launch if none specified.
    pub default_station_id: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            socket_path: default_socket_path(),
            record_dir: default_record_dir(),
            ui: UiConfig::default(),
            lastfm: LastFmConfig::default(),
            listenbrainz: ListenBrainzConfig::default(),
            credentials_in_keyring: false,
            notifications: DesktopNotificationsConfig::default(),
            reconnect_streams: true,
            reconnect_max_delay_secs: default_reconnect_delay(),
            default_station_id: Some("rp-main".to_string()),
        }
    }
}

impl AppConfig {
    pub fn validate(&self) -> Result<()> {
        if self.reconnect_max_delay_secs == 0 || self.reconnect_max_delay_secs > 300 {
            return Err(ResoError::Config(
                "reconnect_max_delay_secs must be between 1 and 300".to_string(),
            ));
        }
        let socket_path_text = self.socket_path.to_string_lossy();
        if socket_path_text.trim().is_empty() || socket_path_text.chars().any(char::is_control) {
            return Err(ResoError::Config(
                "socket_path must be a non-empty path without control characters".to_string(),
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            if self.socket_path.as_os_str().as_bytes().len() > 107 {
                return Err(ResoError::Config(
                    "socket_path must fit within the 107-byte Unix socket path limit".to_string(),
                ));
            }
        }
        #[cfg(not(unix))]
        if socket_path_text.len() > 4096 {
            return Err(ResoError::Config(
                "socket_path cannot exceed 4096 characters".to_string(),
            ));
        }
        let record_dir_text = self.record_dir.to_string_lossy();
        if record_dir_text.trim().is_empty()
            || record_dir_text.len() > 4095
            || record_dir_text.chars().any(char::is_control)
        {
            return Err(ResoError::Config(
                "record_dir must contain 1 to 4095 printable path bytes".to_string(),
            ));
        }
        if !(1..=3600).contains(&self.ui.theme_reload_interval_secs) {
            return Err(ResoError::Config(
                "ui.theme_reload_interval_secs must be between 1 and 3600".to_string(),
            ));
        }
        if let Some(station_id) = self.default_station_id.as_deref() {
            if station_id.trim().is_empty()
                || station_id.len() > 256
                || station_id.chars().any(char::is_control)
            {
                return Err(ResoError::Config(
                    "default_station_id must contain 1 to 256 printable characters".to_string(),
                ));
            }
        }
        if let Some(theme_path) = self.ui.theme_path.as_deref() {
            if theme_path.trim().is_empty()
                || theme_path.len() > 4096
                || theme_path.chars().any(char::is_control)
            {
                return Err(ResoError::Config(
                    "ui.theme_path must contain 1 to 4096 printable characters".to_string(),
                ));
            }
        }
        let valid_themes = [
            "audiophile_dark",
            "cyberpunk",
            "monochrome",
            "high_contrast",
            "wal",
        ];
        if !valid_themes.contains(&self.ui.theme.as_str()) {
            return Err(ResoError::Config(format!(
                "unsupported UI theme: {}",
                self.ui.theme
            )));
        }
        let valid_cover_modes = ["auto", "kitty", "sixel", "halfblocks", "off"];
        if !valid_cover_modes.contains(&self.ui.cover_mode.as_str()) {
            return Err(ResoError::Config(format!(
                "unsupported cover mode: {}",
                self.ui.cover_mode
            )));
        }
        let valid_sort_modes = [
            "default",
            "favorites",
            "favoritesfirst",
            "fav",
            "quality",
            "qualitydesc",
            "hires",
            "name_asc",
            "name",
            "az",
            "name_desc",
            "za",
            "codec",
            "tags",
            "tag",
        ];
        if !valid_sort_modes.contains(&self.ui.default_sort_mode.trim().to_lowercase().as_str()) {
            return Err(ResoError::Config(format!(
                "unsupported default station sort mode: {}",
                self.ui.default_sort_mode
            )));
        }
        if self.ui.station_filter_presets.len() > 50 {
            return Err(ResoError::Config(
                "at most 50 station filter presets are allowed".to_string(),
            ));
        }
        if self.ui.station_collections.len() > 50 {
            return Err(ResoError::Config(
                "at most 50 station collections are allowed".to_string(),
            ));
        }
        let mut preset_names = std::collections::HashSet::new();
        for preset in &self.ui.station_filter_presets {
            let name = preset.name.trim();
            let query = preset.query.trim();
            if name.is_empty() || name.len() > 50 || name.chars().any(char::is_control) {
                return Err(ResoError::Config(
                    "station filter preset names must contain 1 to 50 printable characters"
                        .to_string(),
                ));
            }
            if query.is_empty() || query.len() > 256 || query.chars().any(char::is_control) {
                return Err(ResoError::Config(
                    "station filter preset queries must contain 1 to 256 printable characters"
                        .to_string(),
                ));
            }
            if !preset_names.insert(name.to_lowercase()) {
                return Err(ResoError::Config(format!(
                    "duplicate station filter preset name: {name}"
                )));
            }
        }
        let mut collection_names = std::collections::HashSet::new();
        for collection in &self.ui.station_collections {
            let name = collection.name.trim();
            if name.is_empty() || name.len() > 50 || name.chars().any(char::is_control) {
                return Err(ResoError::Config(
                    "station collection names must contain 1 to 50 printable characters"
                        .to_string(),
                ));
            }
            if !collection_names.insert(name.to_lowercase()) {
                return Err(ResoError::Config(format!(
                    "duplicate station collection name: {name}"
                )));
            }
            if collection.station_ids.len() > 10_000 {
                return Err(ResoError::Config(format!(
                    "station collection '{name}' contains too many stations"
                )));
            }
            let mut station_ids = std::collections::HashSet::new();
            for station_id in &collection.station_ids {
                if station_id.trim().is_empty()
                    || station_id.chars().any(char::is_control)
                    || !station_ids.insert(station_id.to_lowercase())
                {
                    return Err(ResoError::Config(format!(
                        "station collection '{name}' contains an invalid or duplicate station ID"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn default_reconnect_delay() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopNotificationsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub track_changes: bool,
    #[serde(default = "default_true")]
    pub errors: bool,
    #[serde(default)]
    pub recording: bool,
    #[serde(default)]
    pub sleep_timer: bool,
}

impl Default for DesktopNotificationsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            track_changes: true,
            errors: true,
            recording: false,
            sleep_timer: false,
        }
    }
}

/// UI display preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    /// Whether to show the real-time spectrum visualizer bar.
    #[serde(default = "default_true")]
    pub show_visualizer: bool,

    /// Whether the dashboard shows the compact audio path diagnostic strip.
    #[serde(default = "default_true")]
    pub show_audio_path: bool,

    #[serde(default)]
    pub reduced_motion: bool,

    /// Album cover rendering mode: "auto", "kitty", "sixel", "halfblocks", "off".
    #[serde(default = "default_cover_mode")]
    pub cover_mode: String,

    /// TUI color theme ("audiophile_dark", "cyberpunk", "monochrome", "wal").
    #[serde(default = "default_theme")]
    pub theme: String,

    /// Optional explicit path to color scheme file (e.g. `~/.cache/wal/colors.json` or `~/.cache/wal/reso.toml`).
    #[serde(default)]
    pub theme_path: Option<String>,

    /// Whether to watch the theme file and reload dynamically on wallpaper change.
    #[serde(default = "default_true")]
    pub theme_auto_reload: bool,

    /// Interval in seconds for checking theme file modification timestamp. Default: 5 seconds.
    #[serde(default = "default_theme_reload_interval")]
    pub theme_reload_interval_secs: u64,

    /// Default station list sorting mode ("favorites", "default", "quality", "name_asc", "name_desc", "codec", "tags").
    #[serde(default = "default_sort_mode")]
    pub default_sort_mode: String,

    /// Named station catalog filters available from the TUI.
    #[serde(default)]
    pub station_filter_presets: Vec<StationFilterPreset>,

    /// User-managed named groups of station IDs.
    #[serde(default)]
    pub station_collections: Vec<StationCollection>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StationFilterPreset {
    pub name: String,
    pub query: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StationCollection {
    pub name: String,
    #[serde(default)]
    pub station_ids: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn default_cover_mode() -> String {
    "auto".to_string()
}

fn default_theme() -> String {
    "audiophile_dark".to_string()
}

fn default_theme_reload_interval() -> u64 {
    5
}

fn default_sort_mode() -> String {
    "favorites".to_string()
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            show_visualizer: true,
            show_audio_path: true,
            reduced_motion: false,
            cover_mode: default_cover_mode(),
            theme: default_theme(),
            theme_path: None,
            theme_auto_reload: true,
            theme_reload_interval_secs: default_theme_reload_interval(),
            default_sort_mode: default_sort_mode(),
            station_filter_presets: Vec::new(),
            station_collections: Vec::new(),
        }
    }
}

/// Last.fm credentials and preferences.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LastFmConfig {
    pub enabled: bool,
    pub api_key: Option<String>,
    pub api_secret: Option<String>,
    pub session_key: Option<String>,
    pub username: Option<String>,
}

/// ListenBrainz credentials and preferences.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListenBrainzConfig {
    pub enabled: bool,
    pub user_token: Option<String>,
}

/// A radio station / channel representation in `stations.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Station {
    /// Unique slug or identifier (e.g., `rp-main`, `czech-d-dur`).
    pub id: String,

    /// Human-readable name.
    pub name: String,

    /// Audio stream URL.
    pub url: String,

    /// Audio codec (e.g., `FLAC`, `AAC`, `MP3`).
    pub codec: String,

    /// Nominal sample rate in Hz (e.g., 44100, 48000, 96000).
    #[serde(default)]
    pub sample_rate: u32,

    /// Nominal bit depth (e.g., 16, 24).
    #[serde(default)]
    pub bit_depth: u8,

    /// Optional homepage URL.
    pub homepage: Option<String>,

    /// Station tags or genre categories.
    #[serde(default)]
    pub tags: Vec<String>,

    /// Marked as favorite.
    #[serde(default)]
    pub favorite: bool,

    /// Radio Paradise channel ID (0: Main, 1: Mellow, 2: Rock, 3: World/Eclectic).
    pub rp_channel: Option<u32>,
}

impl Station {
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err(ResoError::Config(
                "station ID and name must not be empty".to_string(),
            ));
        }
        if self.id.chars().any(char::is_control) || self.name.chars().any(char::is_control) {
            return Err(ResoError::Config(
                "station ID and name cannot contain control characters".to_string(),
            ));
        }
        let url = reqwest::Url::parse(self.url.trim())
            .map_err(|error| ResoError::Config(format!("invalid station URL: {error}")))?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(ResoError::Config(
                "station URL must be an HTTP or HTTPS URL with a host".to_string(),
            ));
        }
        if self.sample_rate > 384_000 {
            return Err(ResoError::Config(
                "station sample rate cannot exceed 384000 Hz".to_string(),
            ));
        }
        if self.bit_depth > 32 {
            return Err(ResoError::Config(
                "station bit depth cannot exceed 32 bits".to_string(),
            ));
        }
        Ok(())
    }
}

/// Stations catalog wrapper loaded from `~/.config/reso/stations.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct StationsCatalog {
    #[serde(default)]
    pub stations: Vec<Station>,
    /// Bundled stations removed by the user, retained so edits can be restored.
    #[serde(default)]
    pub hidden_stations: Vec<Station>,
}

impl StationsCatalog {
    /// Returns the bundled default audiophile lossless stations catalog loaded from template TOML.
    pub fn default_lossless_stations() -> Self {
        const DEFAULT_TOML: &str = include_str!("default_stations.toml");
        toml::from_str::<StationsCatalog>(DEFAULT_TOML).unwrap_or_default()
    }

    /// Migrates legacy/defunct station URLs and merges newly introduced default stations.
    pub fn migrate_and_merge_defaults(&mut self) -> bool {
        let mut modified = false;
        let defaults = Self::default_lossless_stations();

        // 1. Fix known outdated or broken URLs in existing station configurations
        for station in self.stations.iter_mut() {
            if station.id == "czech-d-dur"
                && (station.url.contains("radio.d-dur.cz") || station.url.contains("d-dur.cz"))
            {
                station.url = "http://amp.cesnet.cz:8000/cro-d-dur.flac".to_string();
                station.sample_rate = 48000;
                station.bit_depth = 24;
                station.codec = "FLAC".to_string();
                modified = true;
            } else if station.id == "sector-space"
                && (station.url.contains("sectorradio.ru:8000")
                    || station.url.contains("sectorradio.ru"))
            {
                station.url = "http://89.223.45.5:8000/space-flac".to_string();
                station.sample_rate = 44100;
                station.bit_depth = 16;
                station.codec = "FLAC".to_string();
                modified = true;
            } else if station.id == "fip-paris" && station.url.contains("fip-midfi.mp3") {
                station.url = "https://icecast.radiofrance.fr/fip-hifi.aac".to_string();
                station.codec = "AAC".to_string();
                station.sample_rate = 48000;
                modified = true;
            } else if station.id == "mother-earth" {
                station.id = "radio-calico".to_string();
                station.name = "Radio Calico (Hi-Res 24-bit/48kHz)".to_string();
                station.url = "https://stream.radio-calico.com/calico".to_string();
                station.codec = "FLAC".to_string();
                station.sample_rate = 48000;
                station.bit_depth = 24;
                station.homepage = Some("https://radio-calico.com".to_string());
                station.tags = vec![
                    "audiophile".to_string(),
                    "hi-res".to_string(),
                    "rock".to_string(),
                    "pop".to_string(),
                ];
                modified = true;
            }
        }

        // 2. Append newly added default stations if not already present in catalog
        for def_st in defaults.stations {
            if !self.stations.iter().any(|s| s.id == def_st.id)
                && !self.hidden_stations.iter().any(|s| s.id == def_st.id)
            {
                self.stations.push(def_st);
                modified = true;
            }
        }

        modified
    }

    /// Adds or updates a station in the catalog.
    pub fn add_station(&mut self, station: Station) {
        if let Some(pos) = self.stations.iter().position(|s| s.id == station.id) {
            self.stations[pos] = station;
        } else {
            self.stations.push(station);
        }
    }

    /// Removes a station from the catalog by ID.
    pub fn remove_station(&mut self, station_id: &str) -> bool {
        let initial_len = self.stations.len();
        let removed_station = self
            .stations
            .iter()
            .find(|station| station.id == station_id)
            .cloned();
        self.stations.retain(|s| s.id != station_id);
        let removed = self.stations.len() < initial_len;
        if let Some(station) = removed_station {
            let bundled = Self::default_lossless_stations()
                .stations
                .iter()
                .any(|default_station| default_station.id == station_id);
            if bundled {
                self.hidden_stations
                    .retain(|hidden| hidden.id != station_id);
                self.hidden_stations.push(station);
            }
        }
        removed
    }

    /// Restores every hidden bundled station, preserving any user edits.
    pub fn restore_hidden_stations(&mut self) -> usize {
        let hidden = std::mem::take(&mut self.hidden_stations);
        let count = hidden.len();
        for station in hidden {
            if !self.stations.iter().any(|visible| visible.id == station.id) {
                self.stations.push(station);
            }
        }
        count
    }

    /// Finds a station by ID, name, or URL.
    pub fn find_station(&self, query: &str) -> Option<&Station> {
        let q = query.trim().to_lowercase();
        let norm_q = crate::util::normalize_stream_url(&q);
        self.stations.iter().find(|s| {
            s.id.to_lowercase() == q
                || s.name.to_lowercase() == q
                || s.name.to_lowercase().contains(&q)
                || crate::util::normalize_stream_url(&s.url.to_lowercase()) == norm_q
        })
    }

    /// Edits an existing station by original ID.
    pub fn edit_station(&mut self, original_id: &str, station: Station) -> bool {
        if let Some(pos) = self.stations.iter().position(|s| s.id == original_id) {
            self.stations[pos] = station;
            true
        } else {
            false
        }
    }
}

/// A structured liked / bookmarked track entry stored in `liked_tracks.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LikedTrack {
    /// Unique track identifier.
    pub id: String,

    /// Formatted timestamp when the track was liked (e.g. `2026-08-26 15:40:00`).
    pub timestamp: String,

    /// Radio station where the track was playing.
    pub station: String,

    /// Track artist.
    pub artist: String,

    /// Track title.
    pub title: String,

    /// Album title if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,

    /// Audio codec when bookmarked (e.g. `FLAC`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,

    /// Sample rate in Hz when bookmarked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,

    /// Bit depth when bookmarked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u8>,
}

impl LikedTrack {
    /// Formats the track as a human-readable display line.
    pub fn display_summary(&self) -> String {
        let album_part = self
            .album
            .as_deref()
            .map(|a| format!(" | Album: {}", a))
            .unwrap_or_default();
        let codec_part = self.codec.as_deref().unwrap_or("FLAC");
        let rate_part = self
            .sample_rate
            .map(|r| format!(" ({})", crate::util::format_sample_rate(r)))
            .unwrap_or_default();

        format!(
            "[{}] {} - {} [Station: {} | Codec: {}{}{}]",
            self.timestamp,
            self.artist,
            self.title,
            self.station,
            codec_part,
            rate_part,
            album_part
        )
    }
}

/// Catalog of liked tracks stored in `~/.config/reso/liked_tracks.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct LikedCatalog {
    #[serde(default)]
    pub tracks: Vec<LikedTrack>,
}

impl LikedCatalog {
    /// Adds a liked track entry to the front of the catalog.
    pub fn add_track(&mut self, track: LikedTrack) {
        // Avoid duplicate consecutive bookmark of the same artist and title
        if let Some(first) = self.tracks.first() {
            if first.artist.to_lowercase() == track.artist.to_lowercase()
                && first.title.to_lowercase() == track.title.to_lowercase()
            {
                return;
            }
        }
        self.tracks.insert(0, track);
    }

    /// Removes a liked track by ID.
    pub fn remove_track(&mut self, track_id: &str) -> bool {
        let initial_len = self.tracks.len();
        self.tracks.retain(|t| t.id != track_id);
        self.tracks.len() < initial_len
    }

    /// Migrates legacy lines from `liked_tracks.md` if available.
    pub fn migrate_from_markdown(content: &str) -> Self {
        let mut tracks = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.starts_with('-') {
                continue;
            }
            // Line format: - `[2026-08-26 12:00:00]` **Artist** - *Title* [Station: Name | Codec: FLAC]
            let ts = if let Some(start) = trimmed.find("`[") {
                if let Some(end) = trimmed[start..].find("]`") {
                    trimmed[start + 2..start + end].to_string()
                } else {
                    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
                }
            } else {
                Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
            };

            let clean_line = trimmed.trim_start_matches('-').trim();
            let mut artist = "Unknown Artist".to_string();
            let mut title = "Liked Track".to_string();
            let mut station = "Reso".to_string();
            let mut codec = Some("FLAC".to_string());

            let mut remaining = clean_line;
            if let Some(pos) = clean_line.rfind("[Station: ") {
                let station_block = &clean_line[pos + 10..];
                if let Some(end_bracket) = station_block.find(']') {
                    let parts: Vec<&str> = station_block[..end_bracket].split('|').collect();
                    if let Some(st) = parts.first() {
                        station = st.trim().to_string();
                    }
                    for part in parts.iter().skip(1) {
                        if let Some(c) = part.trim().strip_prefix("Codec:") {
                            let clean_c = c.trim().split_whitespace().next().unwrap_or("FLAC");
                            codec = Some(clean_c.to_string());
                        }
                    }
                }
                remaining = clean_line[..pos].trim();
            }

            if let Some(ts_end) = remaining.find("]`") {
                remaining = remaining[ts_end + 2..].trim();
            }

            if let Some(hyphen_pos) = remaining.find(" - ") {
                let art_raw = remaining[..hyphen_pos].trim();
                let tit_raw = remaining[hyphen_pos + 3..].trim();
                artist = art_raw.trim_matches('*').trim().to_string();
                title = tit_raw.trim_matches('*').trim().to_string();
            } else if !remaining.is_empty() {
                artist = remaining.trim_matches('*').trim().to_string();
            }

            tracks.push(LikedTrack {
                id: format!("migrated-{}", idx),
                timestamp: ts,
                station,
                artist,
                title,
                album: None,
                codec,
                sample_rate: Some(44100),
                bit_depth: Some(16),
            });
        }
        Self { tracks }
    }
}

/// Central configuration manager for loading and saving settings, stations, and liked tracks.
#[derive(Debug, Clone)]
pub struct ConfigManager {
    config_dir: PathBuf,
    pub config: AppConfig,
    pub catalog: StationsCatalog,
    pub liked_catalog: LikedCatalog,
}

impl ConfigManager {
    /// Loads configuration, stations playlist, and liked tracks from `~/.config/reso/` or creates defaults.
    pub fn load_or_init() -> Result<Self> {
        Self::load_from_dir(config_dir())
    }

    /// Loads configuration, stations playlist, and liked tracks from a specific directory.
    pub fn load_from_dir(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        set_private_permissions(&dir, 0o700)?;

        // 1. App Configuration (`config.toml`)
        let config_file = dir.join("config.toml");
        let mut config = if config_file.exists() {
            set_private_permissions(&config_file, 0o600)?;
            let content = fs::read_to_string(&config_file)?;
            toml::from_str::<AppConfig>(&content).map_err(|error| {
                ResoError::Config(format!("{} is invalid: {error}", config_file.display()))
            })?
        } else {
            let default_cfg = AppConfig::default();
            let content = toml::to_string_pretty(&default_cfg).map_err(ResoError::TomlSer)?;
            fs::write(&config_file, content)?;
            set_private_permissions(&config_file, 0o600)?;
            default_cfg
        };
        hydrate_keyring_credentials(&mut config);
        config.validate()?;

        // 2. Stations Playlist Catalog (`stations.toml`)
        let stations_file = dir.join("stations.toml");
        let (catalog, stations_need_save) = if stations_file.exists() {
            let content = fs::read_to_string(&stations_file)?;
            match toml::from_str::<StationsCatalog>(&content) {
                Ok(mut cat) => {
                    let migrated = cat.migrate_and_merge_defaults();
                    (cat, migrated)
                }
                Err(_) => {
                    let default_cat = StationsCatalog::default_lossless_stations();
                    (default_cat, true)
                }
            }
        } else {
            let default_cat = StationsCatalog::default_lossless_stations();
            (default_cat, true)
        };

        if stations_need_save {
            let serialized = toml::to_string_pretty(&catalog).map_err(ResoError::TomlSer)?;
            fs::write(&stations_file, serialized)?;
        }

        // 3. Liked Tracks Catalog (`liked_tracks.toml` with migration from legacy `liked_tracks.md`)
        let liked_file = dir.join("liked_tracks.toml");
        let legacy_md_file = dir.join("liked_tracks.md");
        let (liked_catalog, liked_need_save) = if liked_file.exists() {
            let content = fs::read_to_string(&liked_file)?;
            (
                toml::from_str::<LikedCatalog>(&content).unwrap_or_default(),
                false,
            )
        } else if legacy_md_file.exists() {
            let md_content = fs::read_to_string(&legacy_md_file).unwrap_or_default();
            let cat = LikedCatalog::migrate_from_markdown(&md_content);
            (cat, true)
        } else {
            (LikedCatalog::default(), false)
        };

        if liked_need_save {
            let serialized = toml::to_string_pretty(&liked_catalog).map_err(ResoError::TomlSer)?;
            fs::write(&liked_file, serialized)?;
        }

        // Ensure recording directory exists
        let _ = fs::create_dir_all(&config.record_dir);

        let manager = Self {
            config_dir: dir,
            config,
            catalog,
            liked_catalog,
        };
        Ok(manager)
    }

    /// Saves the current configuration to `config.toml`.
    pub fn save_config(&self) -> Result<()> {
        self.config.validate()?;
        let config_file = self.config_dir.join("config.toml");
        let mut persisted_config = self.config.clone();
        let stored = [
            keyring_store("lastfm_api_key", self.config.lastfm.api_key.as_deref()),
            keyring_store(
                "lastfm_api_secret",
                self.config.lastfm.api_secret.as_deref(),
            ),
            keyring_store(
                "lastfm_session_key",
                self.config.lastfm.session_key.as_deref(),
            ),
            keyring_store(
                "listenbrainz_user_token",
                self.config.listenbrainz.user_token.as_deref(),
            ),
        ]
        .into_iter()
        .all(|stored| stored);
        persisted_config.credentials_in_keyring = stored;
        if stored {
            persisted_config.lastfm.api_key = None;
            persisted_config.lastfm.api_secret = None;
            persisted_config.lastfm.session_key = None;
            persisted_config.listenbrainz.user_token = None;
        }
        let content = toml::to_string_pretty(&persisted_config).map_err(ResoError::TomlSer)?;
        set_private_permissions(&self.config_dir, 0o700)?;
        fs::write(config_file, content)?;
        set_private_permissions(&self.config_dir.join("config.toml"), 0o600)?;
        Ok(())
    }

    /// Saves the current station catalog to `stations.toml`.
    pub fn save_stations(&self) -> Result<()> {
        let stations_file = self.config_dir.join("stations.toml");
        let content = toml::to_string_pretty(&self.catalog).map_err(ResoError::TomlSer)?;
        fs::write(stations_file, content)?;
        Ok(())
    }

    /// Saves the liked tracks catalog to `liked_tracks.toml`.
    pub fn save_liked_tracks(&self) -> Result<()> {
        let liked_file = self.config_dir.join("liked_tracks.toml");
        let content = toml::to_string_pretty(&self.liked_catalog).map_err(ResoError::TomlSer)?;
        fs::write(liked_file, content)?;
        Ok(())
    }

    /// Bookmarks a track to `liked_tracks.toml`.
    pub fn bookmark_track(
        &mut self,
        station_name: &str,
        artist: &str,
        title: &str,
        album: Option<&str>,
        codec: Option<&str>,
        sample_rate: Option<u32>,
        bit_depth: Option<u8>,
    ) -> Result<LikedTrack> {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let track_id = format!(
            "{}-{}",
            Local::now().timestamp_millis(),
            crate::util::sanitize_filename(artist)
                .chars()
                .take(10)
                .collect::<String>()
        );

        let track = LikedTrack {
            id: track_id,
            timestamp: now,
            station: station_name.to_string(),
            artist: artist.to_string(),
            title: title.to_string(),
            album: album.map(|a| a.to_string()),
            codec: codec.map(|c| c.to_string()),
            sample_rate,
            bit_depth,
        };

        self.liked_catalog.add_track(track.clone());
        self.save_liked_tracks()?;
        Ok(track)
    }

    /// Removes a liked track by ID and persists to `liked_tracks.toml`.
    pub fn remove_liked_track(&mut self, track_id: &str) -> Result<bool> {
        let removed = self.liked_catalog.remove_track(track_id);
        if removed {
            self.save_liked_tracks()?;
        }
        Ok(removed)
    }

    /// Finds a station by ID or by case-insensitive name match.
    pub fn find_station(&self, query: &str) -> Option<&Station> {
        let q_lower = query.to_lowercase();
        // Exact ID match first
        if let Some(s) = self.catalog.stations.iter().find(|s| s.id == query) {
            return Some(s);
        }
        // Case-insensitive ID match
        if let Some(s) = self
            .catalog
            .stations
            .iter()
            .find(|s| s.id.to_lowercase() == q_lower)
        {
            return Some(s);
        }
        // Substring / Name match
        self.catalog
            .stations
            .iter()
            .find(|s| s.name.to_lowercase().contains(&q_lower))
    }

    /// Toggles the favorite status of a station.
    pub fn toggle_favorite(&mut self, station_id: &str) -> bool {
        if let Some(s) = self
            .catalog
            .stations
            .iter_mut()
            .find(|s| s.id == station_id)
        {
            s.favorite = !s.favorite;
            let fav = s.favorite;
            let _ = self.save_stations();
            fav
        } else {
            false
        }
    }

    /// Adds or updates a station in the catalog and persists to `stations.toml`.
    pub fn add_station(&mut self, station: Station) -> Result<()> {
        station.validate()?;
        self.catalog.add_station(station);
        self.save_stations()
    }

    /// Edits an existing station (preserving position or replacing ID) and persists to `stations.toml`.
    pub fn edit_station(&mut self, original_id: &str, updated_station: Station) -> Result<()> {
        updated_station.validate()?;
        if let Some(pos) = self
            .catalog
            .stations
            .iter()
            .position(|s| s.id == original_id)
        {
            self.catalog.stations[pos] = updated_station;
            self.save_stations()?;
            Ok(())
        } else {
            self.add_station(updated_station)
        }
    }

    /// Removes a station from the catalog by ID and persists to `stations.toml`.
    pub fn remove_station(&mut self, station_id: &str) -> Result<bool> {
        let removed = self.catalog.remove_station(station_id);
        if removed {
            self.save_stations()?;
        }
        Ok(removed)
    }

    /// Restores hidden bundled stations and persists the catalog when changed.
    pub fn restore_hidden_stations(&mut self) -> Result<usize> {
        let restored = self.catalog.restore_hidden_stations();
        if restored > 0 {
            self.save_stations()?;
        }
        Ok(restored)
    }
}
