use crate::{capture::Region, i18n::Lang, native::Hotkey};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Last committed capture selection along with the monitor layout it belonged to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCaptureRegion {
    pub region: Region,
    pub monitors: Vec<Region>,
}

impl LastCaptureRegion {
    pub fn new(region: Region, mut monitors: Vec<Region>) -> Self {
        monitors.sort_unstable();
        Self { region, monitors }
    }

    /// Returns true only when the current monitor layout matches the saved layout
    /// identically (positions and sizes) and the region still intersects it.
    pub fn matches_layout(&self, current_monitors: &[Region]) -> bool {
        if self.region.width < 8 || self.region.height < 8 || self.monitors.is_empty() {
            return false;
        }
        let mut cur = current_monitors.to_vec();
        cur.sort_unstable();
        let mut saved = self.monitors.clone();
        saved.sort_unstable();
        if cur != saved {
            return false;
        }
        let r = self.region;
        let rx2 = r.x.saturating_add(r.width as i32);
        let ry2 = r.y.saturating_add(r.height as i32);
        cur.iter().any(|m| {
            let mx2 = m.x.saturating_add(m.width as i32);
            let my2 = m.y.saturating_add(m.height as i32);
            r.x < mx2 && rx2 > m.x && r.y < my2 && ry2 > m.y
        })
    }
}

/// Capture overlay toolbar anchor corner relative to the selection rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToolbarCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl ToolbarCorner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::TopLeft => "top_left",
            Self::TopRight => "top_right",
            Self::BottomLeft => "bottom_left",
            Self::BottomRight => "bottom_right",
        }
    }

    pub fn from_code(s: &str) -> Option<Self> {
        match s.trim() {
            "top_left" => Some(Self::TopLeft),
            "top_right" => Some(Self::TopRight),
            "bottom_left" => Some(Self::BottomLeft),
            "bottom_right" => Some(Self::BottomRight),
            _ => None,
        }
    }

    pub fn is_right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    pub fn is_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }
}

/// Customizable tool or action button on the screenshot capture overlay toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureToolItem {
    Select,
    Arrow,
    Line,
    Shapes,
    Pen,
    Marker,
    Text,
    Number,
    Blur,
    Color,
    Undo,
    Redo,
    Studio,
    Pin,
    Copy,
    Save,
    Close,
}

impl CaptureToolItem {
    pub const ALL: [Self; 17] = [
        Self::Select,
        Self::Arrow,
        Self::Line,
        Self::Shapes,
        Self::Pen,
        Self::Marker,
        Self::Text,
        Self::Number,
        Self::Blur,
        Self::Color,
        Self::Undo,
        Self::Redo,
        Self::Studio,
        Self::Pin,
        Self::Copy,
        Self::Save,
        Self::Close,
    ];

    pub const ANNOTATION_ITEMS: [Self; 10] = [
        Self::Select,
        Self::Arrow,
        Self::Line,
        Self::Shapes,
        Self::Pen,
        Self::Marker,
        Self::Text,
        Self::Number,
        Self::Blur,
        Self::Color,
    ];

    pub const ACTION_ITEMS: [Self; 7] = [
        Self::Undo,
        Self::Redo,
        Self::Studio,
        Self::Pin,
        Self::Copy,
        Self::Save,
        Self::Close,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Arrow => "arrow",
            Self::Line => "line",
            Self::Shapes => "shapes",
            Self::Pen => "pen",
            Self::Marker => "marker",
            Self::Text => "text",
            Self::Number => "number",
            Self::Blur => "blur",
            Self::Color => "color",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Studio => "studio",
            Self::Pin => "pin",
            Self::Copy => "copy",
            Self::Save => "save",
            Self::Close => "close",
        }
    }

    pub fn from_code(s: &str) -> Option<Self> {
        match s.trim() {
            "select" => Some(Self::Select),
            "arrow" => Some(Self::Arrow),
            "line" => Some(Self::Line),
            "shapes" => Some(Self::Shapes),
            "pen" => Some(Self::Pen),
            "marker" => Some(Self::Marker),
            "text" => Some(Self::Text),
            "number" => Some(Self::Number),
            "blur" => Some(Self::Blur),
            "color" => Some(Self::Color),
            "undo" => Some(Self::Undo),
            "redo" => Some(Self::Redo),
            "studio" => Some(Self::Studio),
            "pin" => Some(Self::Pin),
            "copy" => Some(Self::Copy),
            "save" => Some(Self::Save),
            "close" => Some(Self::Close),
            _ => None,
        }
    }

    pub fn canonical_index(self) -> usize {
        Self::ALL.iter().position(|&item| item == self).unwrap_or(0)
    }

    /// Logical divider group used to draw separators between unrelated tool clusters.
    pub fn group(self) -> u8 {
        match self {
            Self::Select
            | Self::Arrow
            | Self::Line
            | Self::Shapes
            | Self::Pen
            | Self::Marker
            | Self::Text
            | Self::Number
            | Self::Blur => 0,
            Self::Color => 1,
            Self::Undo | Self::Redo => 2,
            Self::Studio | Self::Pin | Self::Copy | Self::Save => 3,
            Self::Close => 4,
        }
    }
}

/// Where a capture toolbar item is placed around the chosen corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarSlot {
    Horizontal,
    Vertical,
    Hidden,
}

/// Persistent capture overlay toolbar customization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureToolbarConfig {
    pub corner: ToolbarCorner,
    pub horizontal: Vec<CaptureToolItem>,
    pub vertical: Vec<CaptureToolItem>,
}

impl Default for CaptureToolbarConfig {
    fn default() -> Self {
        Self {
            corner: ToolbarCorner::BottomRight,
            horizontal: CaptureToolItem::ALL.to_vec(),
            vertical: Vec::new(),
        }
    }
}

impl CaptureToolbarConfig {
    /// Lightshot-style L-layout around the given corner:
    /// annotation tools + color + undo/redo on the vertical bar, export/close actions on the horizontal bar.
    pub fn l_layout(corner: ToolbarCorner) -> Self {
        Self {
            corner,
            horizontal: vec![
                CaptureToolItem::Studio,
                CaptureToolItem::Pin,
                CaptureToolItem::Copy,
                CaptureToolItem::Save,
                CaptureToolItem::Close,
            ],
            vertical: vec![
                CaptureToolItem::Select,
                CaptureToolItem::Arrow,
                CaptureToolItem::Line,
                CaptureToolItem::Shapes,
                CaptureToolItem::Pen,
                CaptureToolItem::Marker,
                CaptureToolItem::Text,
                CaptureToolItem::Number,
                CaptureToolItem::Blur,
                CaptureToolItem::Color,
                CaptureToolItem::Undo,
                CaptureToolItem::Redo,
            ],
        }
    }

    pub fn slot(&self, item: CaptureToolItem) -> ToolbarSlot {
        if self.horizontal.contains(&item) {
            ToolbarSlot::Horizontal
        } else if self.vertical.contains(&item) {
            ToolbarSlot::Vertical
        } else {
            ToolbarSlot::Hidden
        }
    }

    pub fn set_slot(&mut self, item: CaptureToolItem, slot: ToolbarSlot) {
        self.horizontal.retain(|&x| x != item);
        self.vertical.retain(|&x| x != item);
        let target = match slot {
            ToolbarSlot::Horizontal => &mut self.horizontal,
            ToolbarSlot::Vertical => &mut self.vertical,
            ToolbarSlot::Hidden => return,
        };
        let rank = item.canonical_index();
        let pos = target
            .iter()
            .position(|x| x.canonical_index() > rank)
            .unwrap_or(target.len());
        target.insert(pos, item);
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_empty(&self) -> bool {
        self.horizontal.is_empty() && self.vertical.is_empty()
    }

    fn normalize(&mut self) {
        let mut seen = Vec::with_capacity(CaptureToolItem::ALL.len());
        self.horizontal.retain(|item| {
            if seen.contains(item) {
                false
            } else {
                seen.push(*item);
                true
            }
        });
        self.vertical.retain(|item| {
            if seen.contains(item) {
                false
            } else {
                seen.push(*item);
                true
            }
        });
    }
}

fn encode_items(items: &[CaptureToolItem]) -> String {
    items
        .iter()
        .map(|item| item.code())
        .collect::<Vec<_>>()
        .join(",")
}

fn decode_items(raw: &str) -> Vec<CaptureToolItem> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    raw.split(',')
        .filter_map(CaptureToolItem::from_code)
        .collect()
}

/// Kalıcı ayar. `%APPDATA%/xscreen/config.json`. Bozuksa varsayılan, eski dosya `.bak`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(skip)]
    pub hotkey: Hotkey,
    #[serde(skip)]
    pub repeat_hotkey: Option<Hotkey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_capture: Option<LastCaptureRegion>,
    /// Empty: `Pictures/XScreen`.
    pub save_dir: String,
    pub copy_png: bool,
    pub include_cursor: bool,
    pub show_magnifier: bool,
    pub run_at_startup: bool,
    pub copy_and_save: bool,
    pub save_original: bool,
    pub privacy_mode: bool,
    pub auto_recovery: bool,
    pub auto_check_updates: bool,
    /// İlk tray bildirimi gösterildi. Bir kez.
    pub greeted: bool,
    pub light_theme: bool,
    #[serde(skip)]
    pub lang: Lang,
    #[serde(skip)]
    pub capture_toolbar: CaptureToolbarConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            repeat_hotkey: Some(Hotkey::default_repeat()),
            last_capture: None,
            save_dir: String::new(),
            copy_png: true,
            include_cursor: false,
            show_magnifier: false,
            run_at_startup: false,
            copy_and_save: false,
            save_original: false,
            privacy_mode: false,
            auto_recovery: false,
            auto_check_updates: false,
            greeted: false,
            light_theme: false,
            lang: Lang::En,
            capture_toolbar: CaptureToolbarConfig::default(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    fn load_from(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match std::str::from_utf8(&bytes).ok().and_then(parse) {
            Some(config) => config,
            None => {
                let _ = std::fs::rename(path, path.with_extension("json.bak"));
                Self::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path().ok_or_else(|| std::io::Error::other("APPDATA yok"))?;
        atomic_write(&path, &self.to_json())
    }

    pub fn save_folder(&self) -> Option<PathBuf> {
        if self.save_dir.is_empty() {
            return crate::native::pictures_dir();
        }
        Some(PathBuf::from(&self.save_dir))
    }

    pub fn effective_save_original(&self) -> bool {
        !self.privacy_mode && self.save_original
    }

    pub fn effective_auto_recovery(&self) -> bool {
        !self.privacy_mode && self.auto_recovery
    }

    fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(&SettingsFile {
            config_version: CONFIG_VERSION,
            hotkey_key: self.hotkey.key,
            hotkey_modifiers: self.hotkey.modifiers,
            repeat_hotkey_key: self.repeat_hotkey.map(|h| h.key),
            repeat_hotkey_modifiers: self.repeat_hotkey.map_or(0, |h| h.modifiers),
            repeat_hotkey_unset: self.repeat_hotkey.is_none(),
            lang: Some(self.lang.code().into()),
            english: None,
            toolbar_version: 2,
            toolbar_corner: Some(self.capture_toolbar.corner.code().into()),
            toolbar_horizontal: Some(encode_items(&self.capture_toolbar.horizontal)),
            toolbar_vertical: Some(encode_items(&self.capture_toolbar.vertical)),
            settings: self.clone(),
        })
        .expect("settings contain only JSON primitives");
        json.push('\n');
        json
    }
}

pub fn config_path() -> Option<PathBuf> {
    crate::storage::profile_dir().map(|dir| dir.join("config.json"))
}

fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    crate::storage::replace(path, text.as_bytes())
}

// Version 0 is the original unversioned, flat file. Keep the wire keys readable
// by older releases. Ordinary settings and their defaults live only on Config.
const CONFIG_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    config_version: u32,
    hotkey_key: u32,
    #[serde(default)]
    hotkey_modifiers: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repeat_hotkey_key: Option<u32>,
    #[serde(default)]
    repeat_hotkey_modifiers: u32,
    #[serde(default)]
    repeat_hotkey_unset: bool,
    lang: Option<String>,
    #[serde(skip_serializing)]
    english: Option<bool>,
    #[serde(default)]
    toolbar_version: u32,
    toolbar_corner: Option<String>,
    toolbar_horizontal: Option<String>,
    toolbar_vertical: Option<String>,
    #[serde(flatten)]
    settings: Config,
}

fn parse(text: &str) -> Option<Config> {
    let file: SettingsFile = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let mut config = file.settings;
    config.hotkey = Hotkey {
        modifiers: file.hotkey_modifiers,
        key: file.hotkey_key,
    };
    if !config.hotkey.is_valid() {
        return None;
    }
    config.repeat_hotkey = if file.repeat_hotkey_unset {
        None
    } else if let Some(key) = file.repeat_hotkey_key {
        let hk = Hotkey {
            modifiers: file.repeat_hotkey_modifiers,
            key,
        };
        hk.is_valid().then_some(hk)
    } else {
        Some(Hotkey::default_repeat())
    };
    if let Some(code) = file.lang {
        config.lang = Lang::from_code(&code);
    } else if file.config_version == 0 && file.english == Some(false) {
        config.lang = Lang::Tr;
    }
    if let Some(corner) = file
        .toolbar_corner
        .as_deref()
        .and_then(ToolbarCorner::from_code)
    {
        config.capture_toolbar.corner = corner;
    }
    let saw_toolbar_bars = file.toolbar_horizontal.is_some() || file.toolbar_vertical.is_some();
    if let Some(items) = file.toolbar_horizontal {
        config.capture_toolbar.horizontal = decode_items(&items);
    }
    if let Some(items) = file.toolbar_vertical {
        config.capture_toolbar.vertical = decode_items(&items);
    }
    config.capture_toolbar.normalize();
    if file.toolbar_version < 2
        && saw_toolbar_bars
        && !config.capture_toolbar.is_empty()
        && config.capture_toolbar.slot(CaptureToolItem::Pin) == ToolbarSlot::Hidden
    {
        let target_slot = [
            CaptureToolItem::Studio,
            CaptureToolItem::Copy,
            CaptureToolItem::Save,
            CaptureToolItem::Close,
        ]
        .into_iter()
        .map(|item| config.capture_toolbar.slot(item))
        .find(|&slot| slot != ToolbarSlot::Hidden)
        .unwrap_or(ToolbarSlot::Horizontal);
        config
            .capture_toolbar
            .set_slot(CaptureToolItem::Pin, target_slot);
    }
    Some(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profiles_isolate_settings_captures_and_recovery() {
        let profile = crate::storage::profile_dir().unwrap();
        if let Some(roaming) = std::env::var_os("APPDATA") {
            assert_ne!(profile, PathBuf::from(roaming).join("xscreen"));
        }
        assert!(config_path().unwrap().starts_with(&profile));
        assert!(Config::default().save_folder().unwrap().starts_with(&profile));
        let recovery = crate::project::recovery_path().unwrap();
        assert!(recovery.starts_with(&profile));
        let config = Config {
            save_dir: profile.join("custom").to_string_lossy().into_owned(),
            ..Config::default()
        };
        config.save().unwrap();
        std::fs::write(&recovery, b"unsaved project").unwrap();

        std::thread::spawn(|| {
            assert_eq!(Config::load(), Config::default());
            Config::default().save().unwrap();
            crate::project::clear_recovery();
        })
        .join()
        .unwrap();
        assert_eq!(Config::load(), config);
        assert_eq!(std::fs::read(recovery).unwrap(), b"unsaved project");
    }

    #[test]
    fn migrated_settings_keep_unicode_language_and_toolbar_across_saves() {
        let old = r#"{"hotkey_key":44,"english":false,
            "save_dir":"C:\\G\u00f6r\u00fcnt\u00fc\\\u0130\u015f\u0131k \ud83d\udcf7",
            "toolbar_horizontal":"copy,save","toolbar_vertical":"pen,pen",
            "future":{"ignored":[1,2]}}"#;
        let config = parse(&format!("\u{feff}{old}")).unwrap();
        assert_eq!(config.save_dir, r"C:\Görüntü\İşık 📷");
        assert_eq!(config.lang, Lang::Tr);
        assert_eq!(
            config.capture_toolbar.slot(CaptureToolItem::Pin),
            ToolbarSlot::Horizontal
        );
        let json = config.to_json();
        let saved: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(saved["config_version"], CONFIG_VERSION);
        assert!(saved.get("english").is_none());
        assert_eq!(parse(&json).unwrap(), config);
        assert_eq!(
            parse(r#"{"hotkey_key":44,"lang":"en","english":false}"#)
                .unwrap()
                .lang,
            Lang::En
        );
    }

    #[test]
    fn malformed_files_are_backed_up_without_changing_their_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        for raw in [
            br#"{"hotkey_key":44,"save_dir":"\ud800"}"#.as_slice(),
            br#"{"hotkey_key":17}"#,
            b"{}",
            b"\xff",
        ] {
            std::fs::write(&path, raw).unwrap();
            assert_eq!(Config::load_from(&path), Config::default());
            let backup = path.with_extension("json.bak");
            assert_eq!(std::fs::read(&backup).unwrap(), raw);
            std::fs::remove_file(backup).unwrap();
        }
    }

    #[test]
    fn old_config_defaults_to_dark_theme_and_english() {
        let config = parse(r#"{"hotkey_key":44,"save_dir":"","copy_png":true}"#).unwrap();
        assert!(!config.light_theme);
        assert!(!config.show_magnifier);
        assert_eq!(config.lang, Lang::En);
        assert!(config.copy_png);
        assert!(!config.save_original);
        assert!(!config.auto_check_updates);
        assert_eq!(config.hotkey.key, 44);
    }

    #[test]
    fn roundtrip_keeps_fields_and_rejects_garbage() {
        let config = Config {
            hotkey: Hotkey {
                modifiers: 2,
                key: 0x70,
            },
            repeat_hotkey: Some(Hotkey {
                modifiers: 6,
                key: 0x52,
            }),
            last_capture: Some(LastCaptureRegion::new(
                Region {
                    x: 10,
                    y: 20,
                    width: 300,
                    height: 200,
                },
                vec![Region {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                }],
            )),
            save_dir: r"C:\Resimler\x".into(),
            copy_png: false,
            include_cursor: true,
            show_magnifier: true,
            run_at_startup: true,
            copy_and_save: true,
            save_original: true,
            privacy_mode: false,
            auto_recovery: true,
            auto_check_updates: true,
            greeted: true,
            light_theme: true,
            lang: Lang::Tr,
            capture_toolbar: CaptureToolbarConfig::l_layout(ToolbarCorner::TopLeft),
        };
        let parsed = parse(&config.to_json()).unwrap();
        assert_eq!(parsed, config);
        assert!(parse("{").is_none());
        assert!(parse(r#"{ "hotkey_key": 1 }"#).is_none());
        let dir = std::env::temp_dir().join(format!("xscreen-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        atomic_write(&path, &config.to_json()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), config.to_json());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arbitrary_hotkeys_roundtrip_and_invalid_ones_fail() {
        for hk in [
            Hotkey {
                modifiers: 6, // Ctrl+Shift
                key: 0x53,    // S
            },
            Hotkey {
                modifiers: 9, // Win+Alt
                key: 0x35,    // 5
            },
            Hotkey {
                modifiers: 0,
                key: 0x13, // Pause
            },
            Hotkey {
                modifiers: 0,
                key: 0x87, // F24
            },
        ] {
            let cfg = Config {
                hotkey: hk,
                ..Config::default()
            };
            let parsed = parse(&cfg.to_json()).unwrap();
            assert_eq!(parsed.hotkey, hk);
        }

        assert!(parse(r#"{ "hotkey_key": 17 }"#).is_none()); // VK_CONTROL
        assert!(parse(r#"{ "hotkey_key": 91 }"#).is_none()); // VK_LWIN
        assert!(parse(r#"{ "hotkey_key": 256 }"#).is_none());
        assert!(parse(r#"{ "hotkey_modifiers": 32, "hotkey_key": 83 }"#).is_none());
    }

    #[test]
    fn capture_toolbar_customization_roundtrip_dedupe_and_reset() {
        let mut tb = CaptureToolbarConfig::default();
        assert!(tb.is_default());
        assert_eq!(tb.corner, ToolbarCorner::BottomRight);
        assert_eq!(tb.slot(CaptureToolItem::Pen), ToolbarSlot::Horizontal);

        tb.corner = ToolbarCorner::TopRight;
        tb.set_slot(CaptureToolItem::Pen, ToolbarSlot::Vertical);
        tb.set_slot(CaptureToolItem::Arrow, ToolbarSlot::Vertical);
        tb.set_slot(CaptureToolItem::Blur, ToolbarSlot::Hidden);
        assert!(!tb.is_default());
        assert_eq!(tb.slot(CaptureToolItem::Pen), ToolbarSlot::Vertical);
        assert_eq!(tb.slot(CaptureToolItem::Blur), ToolbarSlot::Hidden);
        // Canonical ordering preserved inside vertical bar (Arrow before Pen)
        assert_eq!(
            tb.vertical,
            vec![CaptureToolItem::Arrow, CaptureToolItem::Pen]
        );

        let cfg = Config {
            capture_toolbar: tb.clone(),
            ..Config::default()
        };
        let parsed = parse(&cfg.to_json()).unwrap();
        assert_eq!(parsed.capture_toolbar, tb);

        // Duplicate entries across horizontal/vertical and unknown tokens normalize cleanly
        let messy = r#"{
            "hotkey_key": 44,
            "toolbar_version": 2,
            "toolbar_corner": "bottom_left",
            "toolbar_horizontal": "copy,save,copy,unknown_tool",
            "toolbar_vertical": "pen,copy,text,pen"
        }"#;
        let parsed_messy = parse(messy).unwrap();
        assert_eq!(
            parsed_messy.capture_toolbar.corner,
            ToolbarCorner::BottomLeft
        );
        assert_eq!(
            parsed_messy.capture_toolbar.horizontal,
            vec![CaptureToolItem::Copy, CaptureToolItem::Save]
        );
        assert_eq!(
            parsed_messy.capture_toolbar.vertical,
            vec![CaptureToolItem::Pen, CaptureToolItem::Text]
        );
        assert_eq!(
            parsed_messy.capture_toolbar.slot(CaptureToolItem::Pin),
            ToolbarSlot::Hidden
        );

        // Legacy v1 toolbar config automatically receives the new Pin button alongside action buttons
        let legacy = r#"{
            "hotkey_key": 44,
            "toolbar_horizontal": "studio,copy,save,close",
            "toolbar_vertical": "pen,text"
        }"#;
        let parsed_legacy = parse(legacy).unwrap();
        assert_eq!(
            parsed_legacy.capture_toolbar.horizontal,
            vec![
                CaptureToolItem::Studio,
                CaptureToolItem::Pin,
                CaptureToolItem::Copy,
                CaptureToolItem::Save,
                CaptureToolItem::Close,
            ]
        );
        assert_eq!(
            parsed_legacy.capture_toolbar.vertical,
            vec![CaptureToolItem::Pen, CaptureToolItem::Text]
        );

        // Empty bars stay empty instead of snapping back to defaults
        let empty = r#"{
            "hotkey_key": 44,
            "toolbar_horizontal": "",
            "toolbar_vertical": ""
        }"#;
        let parsed_empty = parse(empty).unwrap();
        assert!(parsed_empty.capture_toolbar.is_empty());

        tb.reset();
        assert!(tb.is_default());
    }

    #[test]
    fn last_capture_region_validates_monitor_layout_and_roundtrips() {
        let m1 = Region {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let m2 = Region {
            x: 1920,
            y: 0,
            width: 2560,
            height: 1440,
        };
        let saved = LastCaptureRegion::new(
            Region {
                x: 100,
                y: 120,
                width: 400,
                height: 300,
            },
            vec![m1, m2],
        );
        // Same monitors in different enumeration order match
        assert!(saved.matches_layout(&[m2, m1]));
        // Single monitor removed -> mismatch
        assert!(!saved.matches_layout(&[m1]));
        // Resolution changed -> mismatch
        assert!(!saved.matches_layout(&[
            m1,
            Region {
                width: 1920,
                ..m2
            }
        ]));
        // Monitor repositioned -> mismatch
        assert!(!saved.matches_layout(&[
            m1,
            Region {
                x: -2560,
                ..m2
            }
        ]));

        // Explicit repeat_hotkey = None roundtrips without reverting to default
        let cleared = Config {
            repeat_hotkey: None,
            privacy_mode: true,
            auto_recovery: true,
            ..Config::default()
        };
        let parsed = parse(&cleared.to_json()).unwrap();
        assert_eq!(parsed.repeat_hotkey, None);
        assert!(parsed.privacy_mode);
        assert!(!parsed.effective_auto_recovery());

        // Legacy config without repeat_hotkey field gets Shift+PrintScreen default
        let legacy = parse(r#"{"hotkey_key":44}"#).unwrap();
        assert_eq!(legacy.repeat_hotkey, Some(Hotkey::default_repeat()));
        assert!(!legacy.privacy_mode);
        assert!(!legacy.auto_recovery);
    }
}
