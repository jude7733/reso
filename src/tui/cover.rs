//! Album cover art loader and terminal graphics renderer.

use md5::Digest;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::StatefulWidget;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::StatefulImage;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;

/// Maximum number of decoded album covers kept in memory.
const MAX_CACHE_SIZE: usize = 16;

pub fn cache_artwork(image_bytes: &[u8]) -> Option<String> {
    let format = image::guess_format(image_bytes).ok()?;
    let extension = match format {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::WebP => "webp",
        _ => return None,
    };
    image::load_from_memory_with_format(image_bytes, format).ok()?;
    let cache_dir = directories::BaseDirs::new()?
        .cache_dir()
        .join("reso/covers");
    fs::create_dir_all(&cache_dir).ok()?;
    let digest = format!("{:x}", md5::Md5::digest(image_bytes));
    let path = cache_dir.join(format!("{digest}.{extension}"));
    fs::write(&path, image_bytes).ok()?;
    reqwest::Url::from_file_path(path)
        .ok()
        .map(|url| url.to_string())
}

/// Unicode vinyl disc placeholder when image is loading or unavailable.
const VINYL_ART: [&str; 6] = [
    "  .───────────.  ",
    " /   .─────.   \\ ",
    "|   /   ●   \\   |",
    "|   \\       /   |",
    " \\   `─────'   / ",
    "  `───────────'  ",
];

/// Manages downloading, caching, and rendering album art in the TUI.
pub struct CoverArtManager {
    mode: String,
    auto_protocol: Option<ProtocolType>,
    picker: Option<Picker>,
    cache: HashMap<String, StatefulProtocol>,
    cache_order: VecDeque<String>,
    current_image_key: Option<String>,
    app_icon: Option<StatefulProtocol>,
    last_image: Option<(String, Vec<u8>)>,
}

impl Default for CoverArtManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CoverArtManager {
    /// Discovers the path to the installed or local application icon following standard Linux paths.
    pub fn find_app_icon_path() -> Option<PathBuf> {
        // 1. Check local assets folder in current working directory (e.g. dev/repo run)
        let local_paths = [
            PathBuf::from("assets/reso.png"),
            PathBuf::from("../assets/reso.png"),
            PathBuf::from("../../assets/reso.png"),
        ];
        for p in &local_paths {
            if p.exists() {
                return Some(p.clone());
            }
        }

        // 2. Check executable relative path (e.g. /usr/bin/reso -> /usr/share/icons/...)
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(bin_dir) = exe_path.parent() {
                let exe_rel = [
                    bin_dir.join("../share/icons/hicolor/256x256/apps/reso.png"),
                    bin_dir.join("../share/reso/reso.png"),
                    bin_dir.join("../assets/reso.png"),
                ];
                for p in &exe_rel {
                    if p.exists() {
                        return Some(p.clone());
                    }
                }
            }
        }

        // 3. Check XDG User Data directory (~/.local/share/...)
        if let Some(base_dirs) = directories::BaseDirs::new() {
            let data_home = base_dirs.data_dir();
            let user_paths = [
                data_home.join("icons/hicolor/256x256/apps/reso.png"),
                data_home.join("icons/reso.png"),
                data_home.join("reso/reso.png"),
            ];
            for p in &user_paths {
                if p.exists() {
                    return Some(p.clone());
                }
            }
        }

        // 4. Check system-wide standard FHS locations
        let system_paths = [
            PathBuf::from("/usr/local/share/icons/hicolor/256x256/apps/reso.png"),
            PathBuf::from("/usr/share/icons/hicolor/256x256/apps/reso.png"),
            PathBuf::from("/usr/share/pixmaps/reso.png"),
            PathBuf::from("/usr/share/reso/reso.png"),
        ];
        for p in &system_paths {
            if p.exists() {
                return Some(p.clone());
            }
        }

        None
    }

    /// Creates a new `CoverArtManager`, automatically querying terminal graphics protocol support.
    pub fn new() -> Self {
        Self::new_with_mode("auto")
    }

    /// Creates a renderer using the configured image mode. `off` avoids terminal capability queries.
    pub fn new_with_mode(mode: &str) -> Self {
        let mode = normalize_mode(mode);
        let mut picker = None;
        let mut auto_protocol = None;
        if mode != "off" {
            match Picker::from_query_stdio() {
                Ok(detected) => {
                    auto_protocol = Some(detected.protocol_type());
                    picker = Some(detected);
                }
                Err(_) => {
                    let mut fallback = Picker::from_fontsize((8, 16));
                    fallback.set_protocol_type(ProtocolType::Halfblocks);
                    auto_protocol = Some(ProtocolType::Halfblocks);
                    picker = Some(fallback);
                }
            }
            if let Some(picker) = picker.as_mut() {
                set_protocol_for_mode(picker, &mode, auto_protocol);
            }
        }
        let app_icon = if mode == "off" {
            None
        } else {
            load_app_icon(&mut picker)
        };
        Self {
            mode,
            auto_protocol,
            picker,
            cache: HashMap::new(),
            cache_order: VecDeque::new(),
            current_image_key: None,
            app_icon,
            last_image: None,
        }
    }

    /// Changes the cover-art mode without querying terminal input during the event loop.
    pub fn set_mode(&mut self, mode: &str) -> bool {
        let mode = normalize_mode(mode);
        if self.mode == mode {
            return false;
        }
        self.mode = mode;
        if self.mode == "off" {
            return false;
        }
        if self.picker.is_none() {
            let mut picker = Picker::from_fontsize((8, 16));
            picker.set_protocol_type(ProtocolType::Halfblocks);
            self.auto_protocol = Some(ProtocolType::Halfblocks);
            self.picker = Some(picker);
        }
        if let Some(picker) = self.picker.as_mut() {
            set_protocol_for_mode(picker, &self.mode, self.auto_protocol);
        }
        self.app_icon = load_app_icon(&mut self.picker);
        self.cache.clear();
        self.cache_order.clear();
        self.current_image_key = None;
        let restored_image = self.last_image.clone();
        if let Some((key, bytes)) = restored_image {
            self.load_image(&key, &bytes);
            true
        } else {
            false
        }
    }

    /// Returns true if a graphical application icon is available.
    pub fn has_app_icon(&self) -> bool {
        self.mode != "off" && self.app_icon.is_some()
    }

    /// Renders the embedded application icon (`assets/reso.png`) into the specified area.
    /// Returns `true` if rendered graphically, or `false` if graphics are unavailable.
    pub fn render_app_icon(&mut self, area: Rect, buf: &mut Buffer) -> bool {
        if self.mode == "off" || area.width < 1 || area.height < 1 {
            return false;
        }
        if let Some(protocol) = &mut self.app_icon {
            let image_widget = StatefulImage::new(None);
            StatefulWidget::render(image_widget, area, buf, protocol);
            true
        } else {
            false
        }
    }

    /// Loads image bytes into the renderer cache with FIFO/LRU eviction when full.
    pub fn load_image(&mut self, key: &str, image_bytes: &[u8]) {
        if self.mode == "off" {
            return;
        }
        if let Ok(dyn_img) = image::load_from_memory(image_bytes) {
            if let Some(picker) = &mut self.picker {
                let protocol = picker.new_resize_protocol(dyn_img);
                self.last_image = Some((key.to_string(), image_bytes.to_vec()));

                // Evict if at capacity and key is new
                if self.cache.contains_key(key) {
                    self.cache_order.retain(|k| k != key);
                } else if self.cache.len() >= MAX_CACHE_SIZE {
                    if let Some(oldest) = self.cache_order.pop_front() {
                        self.cache.remove(&oldest);
                    }
                }

                self.cache.insert(key.to_string(), protocol);
                self.cache_order.push_back(key.to_string());
                self.current_image_key = Some(key.to_string());
            }
        }
    }

    /// Returns the number of images currently held in cache.
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// Sets the active image key.
    pub fn set_active_key(&mut self, key: Option<&str>) {
        self.current_image_key = key.map(|s| s.to_string());
        if key.is_none() {
            self.last_image = None;
        }
    }

    /// Renders either the graphical cover or the stylized vinyl placeholder.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        if self.mode == "off" || area.width < 4 || area.height < 4 {
            return;
        }

        if let Some(key) = &self.current_image_key {
            if let Some(protocol) = self.cache.get_mut(key) {
                let image_widget = StatefulImage::new(None);
                StatefulWidget::render(image_widget, area, buf, protocol);
                return;
            }
        }

        // Fallback: render stylized Vinyl / Hi-Res Disc ASCII art
        let start_y = area.top() + (area.height.saturating_sub(VINYL_ART.len() as u16)) / 2;
        for (i, line) in VINYL_ART.iter().enumerate() {
            let y = start_y + i as u16;
            if y < area.bottom() {
                let line_len = line.chars().count() as u16;
                let start_x = area.left() + (area.width.saturating_sub(line_len)) / 2;

                for (cx, ch) in line.chars().enumerate() {
                    let x = start_x + cx as u16;
                    if x < area.right() {
                        let color = if ch == '●' {
                            Color::Cyan
                        } else {
                            Color::Rgb(120, 140, 160)
                        };
                        buf[(x, y)]
                            .set_char(ch)
                            .set_style(Style::default().fg(color).add_modifier(Modifier::BOLD));
                    }
                }
            }
        }
    }
}

fn normalize_mode(mode: &str) -> String {
    match mode {
        "auto" | "kitty" | "sixel" | "halfblocks" | "off" => mode.to_string(),
        _ => "auto".to_string(),
    }
}

fn set_protocol_for_mode(picker: &mut Picker, mode: &str, auto_protocol: Option<ProtocolType>) {
    let protocol = match mode {
        "kitty" => Some(ProtocolType::Kitty),
        "sixel" => Some(ProtocolType::Sixel),
        "halfblocks" => Some(ProtocolType::Halfblocks),
        "off" => None,
        _ => auto_protocol,
    };
    if let Some(protocol) = protocol {
        picker.set_protocol_type(protocol);
    }
}

fn load_app_icon(picker: &mut Option<Picker>) -> Option<StatefulProtocol> {
    let picker = picker.as_mut()?;
    CoverArtManager::find_app_icon_path().and_then(|path| {
        image::open(path)
            .ok()
            .map(|image| picker.new_resize_protocol(image))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cover_art_manager_initial_state() {
        let mut mgr = CoverArtManager::new();
        assert_eq!(mgr.cache_len(), 0);
        mgr.set_active_key(Some("test_key"));
        assert_eq!(mgr.current_image_key.as_deref(), Some("test_key"));
        mgr.set_active_key(None);
        assert_eq!(mgr.current_image_key, None);
    }

    #[test]
    fn test_cover_art_eviction_bound() {
        let mut mgr = CoverArtManager::new();
        let png = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0x63, 0x34, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0xa7, 0x54, 0x38,
            0x80, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        for i in 0..20 {
            mgr.load_image(&format!("key_{}", i), &png);
        }
        assert!(mgr.cache_len() <= 16);
    }
}
