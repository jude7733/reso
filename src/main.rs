//! Main entry point for `reso` internet radio player and audiophile inspector.

pub mod cli;
pub mod config;
pub mod error;
pub mod events;
pub mod inspector;
pub mod integration;
pub mod mpv;
pub mod session;
pub mod tui;
pub mod util;

use clap::Parser;
use cli::{Cli, Commands};
use config::ConfigManager;
use error::{ResoError, Result};
use inspector::status::PipelineStatus;
use integration::api::ApiClient;
use integration::clipboard::copy_to_clipboard;
use integration::mpris::{start_mpris_server, sync_mpris_snapshot, MprisSnapshot, MprisState};
use std::sync::Arc;
use tokio::signal;
use tokio::sync::{mpsc, Mutex};
use util::{format_duration, format_sample_rate, parse_duration_str};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut config_manager = ConfigManager::load_or_init()?;

    match cli.command {
        None | Some(Commands::Tui) => {
            tui::run_tui(config_manager).await?;
        }

        Some(Commands::List(args)) => {
            handle_list_command(&config_manager, args.favorites, args.json)?;
        }

        Some(Commands::Add(args)) => {
            handle_add_command(config_manager, args).await?;
        }

        Some(Commands::Edit(args)) => {
            handle_edit_command(config_manager, args)?;
        }

        Some(Commands::Delete(args)) => {
            handle_delete_command(config_manager, args.station)?;
        }

        Some(Commands::RestoreStations) => {
            let count = config_manager.restore_hidden_stations()?;
            println!("Restored {count} hidden bundled station(s).");
        }

        Some(Commands::Import(args)) => {
            handle_import_command(config_manager, &args.path)?;
        }

        Some(Commands::Export(args)) => {
            integration::playlist::export_playlist(&args.path, &config_manager.catalog)?;
            println!(
                "Exported {} stations to {}",
                config_manager.catalog.stations.len(),
                args.path.display()
            );
        }

        Some(Commands::Check) => {
            handle_check_command(&config_manager).await?;
        }

        Some(Commands::Play(args)) => {
            handle_play_command(config_manager, args.station, args.sleep, args.foreground).await?;
        }

        Some(Commands::Pause) => {
            let playback_session = get_playback_session(&config_manager).await?;
            playback_session.pause().await?;
            println!("Playback paused.");
        }

        Some(Commands::Resume) => {
            let playback_session = get_playback_session(&config_manager).await?;
            playback_session.resume().await?;
            println!("Playback resumed.");
        }

        Some(Commands::Toggle) => {
            let playback_session = get_playback_session(&config_manager).await?;
            playback_session.toggle_pause().await?;
            println!("Toggled playback state.");
        }

        Some(Commands::Stop) => {
            let playback_session = get_playback_session(&config_manager).await?;
            playback_session.stop().await?;
            println!("Playback stopped.");
        }

        Some(Commands::Next) => {
            handle_cycle_station(&config_manager, true).await?;
        }

        Some(Commands::Prev) => {
            handle_cycle_station(&config_manager, false).await?;
        }

        Some(Commands::Current(args)) => {
            handle_current_command(&config_manager, args.json).await?;
        }

        Some(Commands::Search(args)) => {
            handle_search_command(
                config_manager,
                args.query,
                args.codec,
                args.bitrate,
                args.limit,
                args.add,
            )
            .await?;
        }

        Some(Commands::Inspect(args)) => {
            handle_inspect_command(&config_manager, args.json).await?;
        }

        Some(Commands::Record(args)) => {
            handle_record_command(&config_manager, &args.action, args.output).await?;
        }

        Some(Commands::Like) => {
            let mut cm = config_manager;
            handle_like_command(&mut cm).await?;
        }

        Some(Commands::Liked(args)) => {
            handle_liked_command(config_manager, args.action, args.id, args.json)?;
        }

        Some(Commands::Copy) => {
            handle_copy_command(&config_manager).await?;
        }

        Some(Commands::Volume(args)) => {
            handle_volume_command(&config_manager, &args.action).await?;
        }

        Some(Commands::Config) => {
            handle_config_command(&config_manager);
        }

        Some(Commands::Daemon) => {
            handle_daemon_command(config_manager).await?;
        }
    }

    Ok(())
}

fn handle_config_command(config_manager: &ConfigManager) {
    let directory = util::config_dir();
    let config = &config_manager.config;
    println!("Reso effective configuration");
    println!("Config directory:             {}", directory.display());
    println!(
        "Configuration file:           {}",
        directory.join("config.toml").display()
    );
    println!(
        "Station catalog:              {}",
        directory.join("stations.toml").display()
    );
    println!(
        "Liked tracks:                 {}",
        directory.join("liked_tracks.toml").display()
    );
    println!(
        "MPV IPC socket:               {}",
        config.socket_path.display()
    );
    println!(
        "Recording directory:          {}",
        config.record_dir.display()
    );
    println!(
        "Configured stations:          {}",
        config_manager.catalog.stations.len()
    );
    println!(
        "Default station:               {}",
        config.default_station_id.as_deref().unwrap_or("(none)")
    );
    let theme_path = config
        .ui
        .theme_path
        .as_deref()
        .map(util::expand_home_dir)
        .or_else(|| (config.ui.theme == "wal").then(util::default_wal_cache_path));
    println!("UI theme:                      {}", config.ui.theme);
    println!(
        "Theme file:                    {}",
        theme_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "(none)".to_string())
    );
    println!(
        "Theme auto reload:             {}",
        if config.ui.theme_auto_reload {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "Theme reload interval:         {} seconds",
        config.ui.theme_reload_interval_secs
    );
    println!(
        "Dashboard audio path:          {}",
        if config.ui.show_audio_path {
            "shown"
        } else {
            "hidden"
        }
    );
    println!("Cover art mode:                {}", config.ui.cover_mode);
    println!(
        "Default station sort:          {}",
        config.ui.default_sort_mode
    );
    println!(
        "Saved filter presets:          {}",
        config.ui.station_filter_presets.len()
    );
    println!(
        "Station collections:           {}",
        config.ui.station_collections.len()
    );
    println!(
        "Credential storage:            {}",
        if config.credentials_in_keyring {
            "Secret Service keyring"
        } else {
            "private config.toml fallback"
        }
    );
    println!(
        "Visualizer:                    {}",
        if config.ui.show_visualizer {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "Reduced motion:                {}",
        if config.ui.reduced_motion {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "Desktop notifications:         {}",
        if config.notifications.enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "  Track changes:                {}",
        if config.notifications.track_changes {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "  Playback errors:              {}",
        if config.notifications.errors {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "  Recording events:             {}",
        if config.notifications.recording {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "  Sleep timer:                  {}",
        if config.notifications.sleep_timer {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "Automatic stream reconnect:    {}",
        if config.reconnect_streams {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "Reconnect maximum delay:       {} seconds",
        config.reconnect_max_delay_secs
    );
    println!(
        "Last.fm scrobbling:            {}",
        if config.lastfm.enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!(
        "ListenBrainz scrobbling:       {}",
        if config.listenbrainz.enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
}

async fn handle_check_command(config_manager: &ConfigManager) -> Result<()> {
    let results = integration::health::check_stations(&config_manager.catalog.stations)
        .await
        .map_err(ResoError::Config)?;
    let mut reachable = 0;
    println!("Checking {} configured stations...", results.len());
    for result in &results {
        if result.is_reachable() {
            reachable += 1;
            println!(
                "OK   {:<40} HTTP {} ({} ms)",
                util::truncate_str(&result.station_name, 38),
                result.status_code.unwrap_or_default(),
                result.latency_ms
            );
        } else {
            println!(
                "FAIL {:<40} {} ({} ms)",
                util::truncate_str(&result.station_name, 38),
                result.error.as_deref().unwrap_or("Unknown endpoint error"),
                result.latency_ms
            );
        }
    }
    let total = config_manager.catalog.stations.len();
    println!("Reachable: {reachable}/{total}");
    if reachable < total {
        return Err(ResoError::Config(format!(
            "{} station endpoint(s) are unreachable",
            total - reachable
        )));
    }
    Ok(())
}

fn handle_import_command(mut config_manager: ConfigManager, path: &std::path::Path) -> Result<()> {
    let count = integration::playlist::import_playlist(path, &mut config_manager.catalog)?;
    config_manager.save_stations()?;
    println!("Imported {count} stations from {}", path.display());
    Ok(())
}

/// Connects to the MPV IPC server or starts it if required.
async fn get_playback_session(config_manager: &ConfigManager) -> Result<session::PlaybackSession> {
    let mut session = session::PlaybackSession::connect(&config_manager.config).await?;
    session.disown_process();
    Ok(session)
}

/// Handles `reso list`.
fn handle_list_command(
    config_manager: &ConfigManager,
    favorites_only: bool,
    as_json: bool,
) -> Result<()> {
    let stations: Vec<_> = config_manager
        .catalog
        .stations
        .iter()
        .filter(|s| !favorites_only || s.favorite)
        .collect();

    if as_json {
        let json = serde_json::to_string_pretty(&stations)?;
        println!("{}", json);
        return Ok(());
    }

    println!("================================================================================");
    println!("                           RESO CONFIGURED STATIONS                             ");
    println!("================================================================================");
    println!(
        "{:<14} {:<34} {:<6} {:<10} TAGS",
        "ID", "STATION NAME", "CODEC", "RATE"
    );
    println!("--------------------------------------------------------------------------------");

    for st in stations {
        let fav = if st.favorite { "★" } else { " " };
        let rate_str = format_sample_rate(st.sample_rate);
        let tags_str = st.tags.join(", ");
        println!(
            "{} {:<12} {:<34} {:<6} {:<10} {}",
            fav, st.id, st.name, st.codec, rate_str, tags_str
        );
    }
    println!("================================================================================");

    Ok(())
}

/// Handles `reso play <station>`.
async fn handle_play_command(
    config_manager: ConfigManager,
    station_query: Option<String>,
    sleep_arg: Option<String>,
    foreground: bool,
) -> Result<()> {
    let station = match station_query {
        Some(q) => {
            if q.starts_with("http://") || q.starts_with("https://") {
                config::Station {
                    id: "custom-stream".to_string(),
                    name: "Custom Stream".to_string(),
                    url: q,
                    codec: "FLAC".to_string(),
                    sample_rate: 44100,
                    bit_depth: 16,
                    homepage: None,
                    tags: vec!["custom".to_string()],
                    favorite: false,
                    rp_channel: None,
                }
            } else if let Some(s) = config_manager.find_station(&q) {
                s.clone()
            } else {
                return Err(ResoError::Config(format!(
                    "Station '{}' not found in catalog",
                    q
                )));
            }
        }
        None => {
            let default_id = config_manager
                .config
                .default_station_id
                .as_deref()
                .unwrap_or("rp-main");
            config_manager
                .find_station(default_id)
                .cloned()
                .unwrap_or_else(|| config_manager.catalog.stations[0].clone())
        }
    };

    let mut playback_session = get_playback_session(&config_manager).await?;
    let mut rx = playback_session.subscribe();
    playback_session.play_station(&station).await?;
    let client = playback_session.client();

    println!("▶ Streaming: {} [{}]", station.name, station.codec);
    println!("  URL: {}", station.url);

    // Sleep Timer
    let sleep_duration = sleep_arg.as_deref().and_then(parse_duration_str);
    if let Some(dur) = sleep_duration {
        println!("⏳ Sleep timer set for {}", format_duration(dur.as_secs()));
        let client_clone = client.clone();
        tokio::spawn(async move {
            tokio::time::sleep(dur).await;
            println!("\n⏳ Sleep timer elapsed. Stopping playback.");
            let _ = client_clone.stop().await;
        });
    }

    if foreground {
        println!("Press Ctrl+C to stop...");
        tokio::select! {
            _ = signal::ctrl_c() => {
                println!("\nStopping playback...");
                let _ = client.stop().await;
            }
            _ = async {
                while let Ok(ev) = rx.recv().await {
                    match ev {
                        events::MpvEvent::Metadata(metadata) => {
                            println!("♪ Now Playing: {}", metadata.display_name());
                        }
                        events::MpvEvent::Error(error) => {
                            eprintln!("Playback error: {error}");
                        }
                        _ => {}
                    }
                }
            } => {}
        }
    }

    Ok(())
}

/// Cycles to next or previous station.
async fn handle_cycle_station(config_manager: &ConfigManager, forward: bool) -> Result<()> {
    let playback_session = get_playback_session(config_manager).await?;
    let stations = &config_manager.catalog.stations;
    if stations.is_empty() {
        return Ok(());
    }

    let target_idx = if forward { 0 } else { stations.len() - 1 };
    let st = &stations[target_idx];
    playback_session.play_station(st).await?;
    println!("▶ Switched to: {} [{}]", st.name, st.codec);
    Ok(())
}

/// Handles `reso current`.
async fn handle_current_command(config_manager: &ConfigManager, as_json: bool) -> Result<()> {
    let playback_session = get_playback_session(config_manager).await?;
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    let snapshot = playback_session.snapshot().await;
    let catalog_rate = snapshot
        .current_station
        .as_ref()
        .map(|station| station.sample_rate)
        .filter(|rate| *rate > 0);
    let status =
        PipelineStatus::evaluate(&snapshot.audio_params, snapshot.mpv_volume, catalog_rate);

    if as_json {
        let json = serde_json::to_string_pretty(&status)?;
        println!("{}", json);
    } else {
        println!("=================================================================");
        println!("                     RESO CURRENT PLAYBACK                       ");
        println!("=================================================================");
        println!(
            "Station:           {}",
            snapshot
                .current_station
                .as_ref()
                .map(|station| station.name.as_str())
                .unwrap_or("None")
        );
        println!(
            "Playback State:    {}",
            match snapshot.playback_state {
                events::PlaybackState::Stopped => "Stopped",
                events::PlaybackState::Buffering => "Buffering",
                events::PlaybackState::Playing => "Playing",
                events::PlaybackState::Paused => "Paused",
            }
        );
        if let Some(error) = &snapshot.last_error {
            println!("Last Error:        {error}");
        }
        println!(
            "MPV Codec (observed): {}",
            if status.source_codec.is_empty() {
                "Not reported"
            } else {
                &status.source_codec
            }
        );
        if let Some(station) = &snapshot.current_station {
            println!("Catalog Codec:        {} (nominal)", station.codec);
            if station.sample_rate > 0 {
                println!(
                    "Catalog Rate:         {} (nominal)",
                    format_sample_rate(station.sample_rate)
                );
            }
        }
        println!(
            "MPV Output Rate:      {}",
            if status.source_rate > 0 {
                format_sample_rate(status.source_rate)
            } else {
                "Not reported".to_string()
            }
        );
        println!(
            "PipeWire Sink:     {}",
            status
                .pw_sink
                .as_ref()
                .map(|s| s.description.as_str())
                .unwrap_or("Not detected")
        );
        println!(
            "Sink Clock Rate:   {}",
            status
                .pw_sink_rate
                .filter(|rate| *rate > 0)
                .map(format_sample_rate)
                .unwrap_or_else(|| "Not reported".to_string())
        );
        println!(
            "Hardware DAC:      {}",
            status.alsa_card_name.as_deref().unwrap_or("Not detected")
        );
        println!(
            "Bit-Perfect Verdict: {:?}",
            status
                .verdict
                .unwrap_or(inspector::status::BitPerfectVerdict::Idle)
        );
        println!("=================================================================");
    }

    Ok(())
}

/// Handles `reso search`.
async fn handle_search_command(
    mut config_manager: ConfigManager,
    query: String,
    codec: Option<String>,
    bitrate: Option<u32>,
    limit: usize,
    add_to_catalog: bool,
) -> Result<()> {
    let api = ApiClient::new();
    println!(
        "🔍 Searching Radio-Browser for '{}' (codec: {:?})...",
        query, codec
    );
    let results = api
        .search_radio_browser(&query, codec.as_deref(), bitrate, limit)
        .await?;

    if results.is_empty() {
        println!("No matching stations found.");
        return Ok(());
    }

    println!("Found {} stations:\n", results.len());
    println!("{:<12} {:<34} {:<8} TAGS", "ID", "STATION NAME", "CODEC");
    println!("--------------------------------------------------------------------------------");

    for st in &results {
        println!(
            "{:<12} {:<34} {:<8} {}",
            st.id,
            st.name,
            st.codec,
            st.tags.join(", ")
        );
        if add_to_catalog {
            let _ = config_manager.add_station(st.clone());
        }
    }

    if add_to_catalog {
        println!(
            "\n✓ Added {} stations to ~/.config/reso/stations.toml",
            results.len()
        );
    }

    Ok(())
}

/// Handles `reso inspect`.
async fn handle_inspect_command(config_manager: &ConfigManager, as_json: bool) -> Result<()> {
    let playback_session = get_playback_session(config_manager).await?;
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    let snapshot = playback_session.snapshot().await;
    let catalog_rate = snapshot
        .current_station
        .as_ref()
        .map(|station| station.sample_rate)
        .filter(|rate| *rate > 0);
    let status =
        PipelineStatus::evaluate(&snapshot.audio_params, snapshot.mpv_volume, catalog_rate);

    if as_json {
        let json = serde_json::to_string_pretty(&status)?;
        println!("{}", json);
    } else {
        print!("{}", status.format_cli_report());
    }

    Ok(())
}

/// Handles `reso record`.
async fn handle_record_command(
    config_manager: &ConfigManager,
    action: &str,
    output: Option<std::path::PathBuf>,
) -> Result<()> {
    let playback_session = get_playback_session(config_manager).await?;

    match action {
        "start" => {
            let path = playback_session.start_recording(output).await?;
            println!("🔴 Recording started -> {}", path.display());
        }
        "stop" => {
            if let Some(prev) = playback_session.stop_recording().await? {
                println!("⏹ Recording stopped -> {}", prev.display());
            } else {
                println!("No active recording was running.");
            }
        }
        "status" => {
            let (is_recording, path) = playback_session.recording_status().await?;
            if is_recording {
                if let Some(path) = path {
                    println!("🔴 Recording in progress -> {}", path.display());
                } else {
                    println!("🔴 Recording in progress.");
                }
            } else {
                println!("⏹ Not recording.");
            }
        }
        _ => {
            let (is_recording, _) = playback_session.recording_status().await?;
            if is_recording {
                if let Some(prev) = playback_session.stop_recording().await? {
                    println!("⏹ Recording stopped -> {}", prev.display());
                }
            } else {
                let path = playback_session.start_recording(output).await?;
                println!("🔴 Recording started -> {}", path.display());
            }
        }
    }

    Ok(())
}

/// Handles `reso add <url>`.
async fn handle_add_command(mut config_manager: ConfigManager, args: cli::AddArgs) -> Result<()> {
    let clean_url = args.url.trim().to_string();
    if clean_url.is_empty() {
        return Err(ResoError::Config("Stream URL cannot be empty".to_string()));
    }

    let (codec, sample_rate, bit_depth, auto_name, auto_tags, is_lossless) = if !args.no_test {
        println!("⏳ Testing radio stream endpoint: {}", clean_url);
        match integration::prober::StreamProber::probe_endpoint(&clean_url).await {
            Ok(probe) => {
                println!("✓ Stream verified successfully!");
                println!(
                    "  • Codec:       {} ({})",
                    probe.codec,
                    if probe.is_lossless {
                        "Lossless"
                    } else {
                        "Lossy"
                    }
                );
                println!("  • Sample Rate: {}", format_sample_rate(probe.sample_rate));
                println!("  • Bit Depth:   {}-bit", probe.bit_depth);
                if let Some(br) = probe.bitrate_kbps {
                    println!("  • Bitrate:     {} kbps", br);
                }
                (
                    probe.codec,
                    probe.sample_rate,
                    probe.bit_depth,
                    probe.suggested_name,
                    probe.tags,
                    probe.is_lossless,
                )
            }
            Err(e) => {
                eprintln!("✗ Stream probe failed: {}", e);
                return Err(ResoError::Config(format!(
                    "Failed to connect to stream: {}",
                    e
                )));
            }
        }
    } else {
        (
            "FLAC".to_string(),
            44100,
            16,
            integration::prober::infer_name_from_url(&clean_url),
            vec!["custom".to_string()],
            true,
        )
    };

    let name = args.name.unwrap_or(auto_name);
    let mut tags: Vec<String> = if let Some(t_str) = args.tags {
        t_str
            .split([';', ',', '/'])
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect()
    } else {
        auto_tags
    };

    if is_lossless && !tags.contains(&"lossless".to_string()) {
        tags.push("lossless".to_string());
    }

    let slug_id = util::sanitize_filename(&name)
        .to_lowercase()
        .replace(' ', "-");

    let station = config::Station {
        id: slug_id,
        name: name.clone(),
        url: clean_url,
        codec,
        sample_rate,
        bit_depth,
        homepage: None,
        tags,
        favorite: false,
        rp_channel: None,
    };

    config_manager.add_station(station)?;
    println!(
        "✓ Station '{}' added to catalog (~/.config/reso/stations.toml).",
        name
    );
    Ok(())
}

/// Handles `reso edit <station> [flags]`.
fn handle_edit_command(mut config_manager: ConfigManager, args: cli::EditArgs) -> Result<()> {
    let target = config_manager.find_station(&args.station).cloned();
    let existing = match target {
        Some(st) => st,
        None => {
            return Err(ResoError::Config(format!(
                "Station '{}' not found in catalog",
                args.station
            )))
        }
    };

    let name = args.name.unwrap_or(existing.name);
    let url = args.url.unwrap_or(existing.url);
    let codec = args.codec.unwrap_or(existing.codec);
    let sample_rate = args.sample_rate.unwrap_or(existing.sample_rate);
    let bit_depth = args.bit_depth.unwrap_or(existing.bit_depth);
    let tags = if let Some(t_str) = args.tags {
        t_str
            .split([';', ',', '/'])
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect()
    } else {
        existing.tags
    };

    let updated = config::Station {
        id: existing.id.clone(),
        name: name.clone(),
        url,
        codec,
        sample_rate: if sample_rate == 0 { 44100 } else { sample_rate },
        bit_depth: if bit_depth == 0 { 16 } else { bit_depth },
        homepage: existing.homepage,
        tags,
        favorite: existing.favorite,
        rp_channel: existing.rp_channel,
    };

    config_manager.edit_station(&existing.id, updated)?;
    println!(
        "✓ Updated station '{}' [{}] in stations.toml.",
        name, existing.id
    );
    Ok(())
}

/// Handles `reso delete <station>`.
fn handle_delete_command(mut config_manager: ConfigManager, station_query: String) -> Result<()> {
    let target_station = config_manager.find_station(&station_query).cloned();
    match target_station {
        Some(st) => {
            config_manager.remove_station(&st.id)?;
            println!("✓ Removed station '{}' [{}] from catalog.", st.name, st.id);
            Ok(())
        }
        None => Err(ResoError::Config(format!(
            "Station '{}' not found in catalog",
            station_query
        ))),
    }
}

/// Handles `reso like`.
async fn handle_like_command(config_manager: &mut ConfigManager) -> Result<()> {
    let (artist, title, album, station, codec, sample_rate, bit_depth) =
        if let Ok(mut playback_session) = get_playback_session(config_manager).await {
            let mut rx = playback_session.subscribe();
            let mut meta = events::TrackMetadata::default();
            let mut params = events::AudioStreamParams::default();
            let timeout = tokio::time::sleep(tokio::time::Duration::from_millis(60));
            tokio::pin!(timeout);
            loop {
                tokio::select! {
                    _ = &mut timeout => break,
                    Ok(ev) = rx.recv() => {
                        match ev {
                            events::MpvEvent::Metadata(m) => meta = m,
                            events::MpvEvent::AudioParams(p) => params = p,
                            _ => {}
                        }
                    }
                }
            }
            let art = meta.artist.unwrap_or_else(|| "Unknown Artist".to_string());
            let tit = meta
                .title
                .or(meta.raw_title)
                .unwrap_or_else(|| "Lossless Stream".to_string());
            let alb = meta.album;
            let cdc = if params.codec.is_empty() {
                None
            } else {
                Some(params.codec)
            };
            let sr = if params.sample_rate > 0 {
                Some(params.sample_rate)
            } else {
                None
            };
            let bd = params.bit_depth;
            (art, tit, alb, "Reso Stream".to_string(), cdc, sr, bd)
        } else {
            (
                "Unknown Artist".to_string(),
                "Bookmarked Track".to_string(),
                None,
                "Reso".to_string(),
                Some("FLAC".to_string()),
                Some(44100),
                Some(16),
            )
        };

    let track = config_manager.bookmark_track(
        &station,
        &artist,
        &title,
        album.as_deref(),
        codec.as_deref(),
        sample_rate,
        bit_depth,
    )?;

    println!("✓ Liked track saved to ~/.config/reso/liked_tracks.toml:");
    println!("  • {}", track.display_summary());
    Ok(())
}

/// Handles `reso liked`.
fn handle_liked_command(
    mut config_manager: ConfigManager,
    action: String,
    id: Option<String>,
    as_json: bool,
) -> Result<()> {
    match action.as_str() {
        "delete" | "remove" | "rm" => {
            if let Some(track_id) = id {
                let removed = config_manager.remove_liked_track(&track_id)?;
                if removed {
                    println!(
                        "✓ Removed track '{}' from ~/.config/reso/liked_tracks.toml.",
                        track_id
                    );
                } else {
                    println!("✗ Track with ID '{}' not found.", track_id);
                }
            } else {
                return Err(ResoError::Config(
                    "Please specify --id <track_id> to delete".to_string(),
                ));
            }
        }
        _ => {
            let tracks = &config_manager.liked_catalog.tracks;
            if as_json {
                let json = serde_json::to_string_pretty(tracks)?;
                println!("{}", json);
                return Ok(());
            }

            println!(
                "================================================================================"
            );
            println!(
                "                           RESO LIKED TRACKS HISTORY                            "
            );
            println!(
                "================================================================================"
            );
            println!(
                "{:<20} {:<24} {:<24} {:<10}",
                "TIMESTAMP", "ARTIST", "TITLE", "STATION"
            );
            println!(
                "--------------------------------------------------------------------------------"
            );
            for t in tracks {
                println!(
                    "{:<20} {:<24} {:<24} {:<10}",
                    t.timestamp,
                    util::truncate_str(&t.artist, 22),
                    util::truncate_str(&t.title, 22),
                    util::truncate_str(&t.station, 10),
                );
            }
            println!(
                "================================================================================"
            );
            println!(
                "Total: {} tracks bookmarked (~/.config/reso/liked_tracks.toml)",
                tracks.len()
            );
        }
    }
    Ok(())
}

/// Handles `reso copy`.
async fn handle_copy_command(_config_manager: &ConfigManager) -> Result<()> {
    copy_to_clipboard("Reso Lossless Radio")?;
    println!("✓ Copied track info to system clipboard.");
    Ok(())
}

/// Handles `reso volume`.
async fn handle_volume_command(config_manager: &ConfigManager, action: &str) -> Result<()> {
    let playback_session = get_playback_session(config_manager).await?;
    let state = match action {
        "get" => playback_session.refresh_hardware_volume().await?,
        "up" => playback_session.adjust_hardware_volume(0.05).await?,
        "down" => playback_session.adjust_hardware_volume(-0.05).await?,
        "mute" => playback_session.toggle_hardware_mute().await?,
        value => {
            let numeric = value
                .trim_end_matches('%')
                .parse::<f64>()
                .map_err(|_| ResoError::Config(format!("Invalid hardware volume: {value}")))?;
            if !numeric.is_finite() {
                return Err(ResoError::Config(
                    "Hardware volume must be a finite number".to_string(),
                ));
            }
            let percent = if value.ends_with('%') || numeric > 1.5 {
                numeric
            } else {
                numeric * 100.0
            };
            playback_session
                .set_hardware_volume_percent(percent)
                .await?
        }
    };
    println!("{}", state.status);
    Ok(())
}

/// Handles `reso daemon`.
async fn sync_mpris_from_session(
    playback_session: &session::PlaybackSession,
    mpris: &Arc<Mutex<MprisState>>,
) {
    let snapshot = playback_session.snapshot().await;
    let volume = playback_session
        .refresh_hardware_volume()
        .await
        .map(|state| state.volume * 100.0)
        .unwrap_or(snapshot.hardware_volume * 100.0);
    sync_mpris_snapshot(mpris, MprisSnapshot::from_playback(&snapshot, volume)).await;
}

async fn handle_daemon_command(config_manager: ConfigManager) -> Result<()> {
    println!("Launching Reso background daemon (MPV + MPRIS2)...");
    let _session_lock = session::SessionLock::acquire(&config_manager.config.socket_path)?;
    let mut playback_session = session::PlaybackSession::connect(&config_manager.config).await?;
    let mut mpv_rx = playback_session.subscribe();
    let initial_snapshot = playback_session.snapshot().await;
    let (action_tx, mut action_rx) = mpsc::channel::<events::AppAction>(64);
    let mpris = start_mpris_server(action_tx).await?;
    let initial_volume = playback_session
        .refresh_hardware_volume()
        .await
        .map(|state| state.volume * 100.0)
        .unwrap_or(initial_snapshot.hardware_volume * 100.0);
    sync_mpris_snapshot(
        &mpris,
        MprisSnapshot::from_playback(&initial_snapshot, initial_volume),
    )
    .await;

    println!("✓ Reso daemon active. MPRIS2 interface exposed on D-Bus.");
    println!("Press Ctrl+C to terminate daemon.");

    let mut current_station_index = initial_snapshot
        .current_station
        .as_ref()
        .and_then(|current| {
            config_manager
                .catalog
                .stations
                .iter()
                .position(|station| station.id == current.id)
        });
    tokio::select! {
        _ = signal::ctrl_c() => {
            println!("\nDaemon stopping.");
        }
        _ = async {
            loop {
                tokio::select! {
                    Some(action) = action_rx.recv() => match action {
                        events::AppAction::Play(st) => {
                            let _ = playback_session.play_station(&st).await;
                            current_station_index = config_manager.catalog.stations.iter().position(|station| station.id == st.id);
                            sync_mpris_from_session(&playback_session, &mpris).await;
                        }
                        events::AppAction::Pause => { let _ = playback_session.pause().await; }
                        events::AppAction::Resume => { let _ = playback_session.resume().await; }
                        events::AppAction::TogglePause => { let _ = playback_session.toggle_pause().await; }
                        events::AppAction::Stop => {
                            let _ = playback_session.stop().await;
                            sync_mpris_from_session(&playback_session, &mpris).await;
                        }
                        events::AppAction::ToggleRecord => {
                            if let Err(error) = playback_session.toggle_recording().await {
                                eprintln!("Recording toggle failed: {error}");
                            }
                        }
                        events::AppAction::StartRecord(path) => {
                            if let Err(error) = playback_session.start_recording(path).await {
                                eprintln!("Recording start failed: {error}");
                            }
                        }
                        events::AppAction::StopRecord => {
                            if let Err(error) = playback_session.stop_recording().await {
                                eprintln!("Recording stop failed: {error}");
                            }
                        }
                        events::AppAction::SetVolume(volume) => {
                            if playback_session.set_hardware_volume_percent(volume).await.is_ok() {
                                sync_mpris_from_session(&playback_session, &mpris).await;
                            }
                        }
                        action @ (events::AppAction::NextStation | events::AppAction::PrevStation) => {
                            let stations = &config_manager.catalog.stations;
                            if !stations.is_empty() {
                                let index = match (current_station_index, action) {
                                    (Some(current), events::AppAction::NextStation) => (current + 1) % stations.len(),
                                    (Some(current), events::AppAction::PrevStation) => current.checked_sub(1).unwrap_or(stations.len() - 1),
                                    (_, events::AppAction::NextStation) => 0,
                                    (_, events::AppAction::PrevStation) => stations.len() - 1,
                                    _ => unreachable!(),
                                };
                                let station = &stations[index];
                                let _ = playback_session.play_station(station).await;
                                current_station_index = Some(index);
                                sync_mpris_from_session(&playback_session, &mpris).await;
                            }
                        }
                        events::AppAction::Quit => break,
                        _ => {}
                    },
                    Ok(event) = mpv_rx.recv() => {
                        match event {
                            events::MpvEvent::State(_) | events::MpvEvent::Volume(_) => {
                                sync_mpris_from_session(&playback_session, &mpris).await;
                            }
                            events::MpvEvent::Metadata(metadata) => {
                                let (old_title, station) = {
                                    let state = mpris.lock().await;
                                    (state.track_metadata.display_name(), state.station_name.clone())
                                };
                                let changed = old_title != metadata.display_name();
                                sync_mpris_from_session(&playback_session, &mpris).await;
                                if changed && config_manager.config.notifications.enabled
                                    && config_manager.config.notifications.track_changes
                                    && (metadata.title.is_some() || metadata.raw_title.is_some())
                                {
                                    let summary = format!("Now playing on {station}");
                                    let body = metadata.display_name();
                                    if let Err(error) = integration::notifications::notify(&summary, &body).await {
                                        eprintln!("Desktop notification unavailable: {error}");
                                    }
                                }
                            }
                            events::MpvEvent::Error(error) => {
                                if config_manager.config.notifications.enabled && config_manager.config.notifications.errors {
                                    if let Err(error) = integration::notifications::notify("Reso playback error", &error).await {
                                        eprintln!("Desktop notification unavailable: {error}");
                                    }
                                }
                            }
                            events::MpvEvent::RecordingState { is_recording, .. } => {
                                if config_manager.config.notifications.enabled && config_manager.config.notifications.recording {
                                    let title = if is_recording { "Recording started" } else { "Recording saved" };
                                    if let Err(error) = integration::notifications::notify(title, "Reso radio stream").await {
                                        eprintln!("Desktop notification unavailable: {error}");
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    else => break,
                }
            }
        } => {}
    }

    Ok(())
}
