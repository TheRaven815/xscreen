use crate::{i18n::Lang, native::Hotkey};
use std::path::{Path, PathBuf};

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub hotkey: Hotkey,
    /// Empty: `Pictures/xscreen`.
    pub save_dir: String,
    pub copy_png: bool,
    pub include_cursor: bool,
    pub show_magnifier: bool,
    pub run_at_startup: bool,
    pub copy_and_save: bool,
    /// İlk tray bildirimi gösterildi. Bir kez.
    pub greeted: bool,
    pub light_theme: bool,
    pub lang: Lang,
    pub capture_toolbar: CaptureToolbarConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            save_dir: String::new(),
            copy_png: true,
            include_cursor: false,
            show_magnifier: false,
            run_at_startup: false,
            copy_and_save: false,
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
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match parse(&text) {
            Some(config) => config,
            None => {
                let _ = std::fs::rename(&path, path.with_extension("json.bak"));
                Self::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path().ok_or_else(|| std::io::Error::other("APPDATA yok"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        atomic_write(&path, &self.to_json())
    }

    pub fn save_folder(&self) -> Option<PathBuf> {
        if self.save_dir.is_empty() {
            return crate::native::pictures_dir();
        }
        Some(PathBuf::from(&self.save_dir))
    }

    fn to_json(&self) -> String {
        format!(
            "{{\n  \"hotkey_modifiers\": {},\n  \"hotkey_key\": {},\n  \"save_dir\": \"{}\",\n  \"copy_png\": {},\n  \"include_cursor\": {},\n  \"show_magnifier\": {},\n  \"run_at_startup\": {},\n  \"copy_and_save\": {},\n  \"greeted\": {},\n  \"light_theme\": {},\n  \"lang\": \"{}\",\n  \"toolbar_version\": 2,\n  \"toolbar_corner\": \"{}\",\n  \"toolbar_horizontal\": \"{}\",\n  \"toolbar_vertical\": \"{}\"\n}}\n",
            self.hotkey.modifiers,
            self.hotkey.key,
            json_escape(&self.save_dir),
            bool_json(self.copy_png),
            bool_json(self.include_cursor),
            bool_json(self.show_magnifier),
            bool_json(self.run_at_startup),
            bool_json(self.copy_and_save),
            bool_json(self.greeted),
            bool_json(self.light_theme),
            self.lang.code(),
            self.capture_toolbar.corner.code(),
            encode_items(&self.capture_toolbar.horizontal),
            encode_items(&self.capture_toolbar.vertical),
        )
    }
}

pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("xscreen").join("config.json"))
}

fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("json.part");
    std::fs::write(&tmp, text)?;
    if std::fs::rename(&tmp, path).is_err() {
        // Windows: hedef varsa rename olmaz.
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

fn bool_json(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn parse(text: &str) -> Option<Config> {
    let mut config = Config::default();
    let mut saw_key = false;
    let mut toolbar_version: u32 = 1;
    let mut saw_toolbar_bars = false;
    for (key, value) in fields(text)? {
        match key {
            "hotkey_modifiers" => config.hotkey.modifiers = value.parse().ok()?,
            "hotkey_key" => {
                config.hotkey.key = value.parse().ok()?;
                saw_key = true;
            }
            "save_dir" => config.save_dir = unescape(value)?,
            "copy_png" => config.copy_png = parse_bool(value)?,
            "include_cursor" => config.include_cursor = parse_bool(value)?,
            "show_magnifier" => config.show_magnifier = parse_bool(value)?,
            "run_at_startup" => config.run_at_startup = parse_bool(value)?,
            "english" => {
                if let Some(en) = parse_bool(value) {
                    config.lang = if en { Lang::En } else { Lang::Tr };
                }
            }
            "lang" => config.lang = Lang::from_code(&unescape(value)?),
            "copy_and_save" => config.copy_and_save = parse_bool(value)?,
            "greeted" => config.greeted = parse_bool(value)?,
            "light_theme" => config.light_theme = parse_bool(value)?,
            "toolbar_version" => {
                if let Ok(v) = value.parse::<u32>() {
                    toolbar_version = v;
                }
            }
            "toolbar_corner" => {
                if let Some(corner) = ToolbarCorner::from_code(&unescape(value)?) {
                    config.capture_toolbar.corner = corner;
                }
            }
            "toolbar_horizontal" => {
                saw_toolbar_bars = true;
                config.capture_toolbar.horizontal = decode_items(&unescape(value)?);
            }
            "toolbar_vertical" => {
                saw_toolbar_bars = true;
                config.capture_toolbar.vertical = decode_items(&unescape(value)?);
            }
            _ => {}
        }
    }
    config.capture_toolbar.normalize();
    if toolbar_version < 2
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
    if !saw_key || !config.hotkey.is_valid() {
        return None;
    }
    Some(config)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Düz nesne. İç içe yok. Bilinmeyen anahtar atlanır.
fn fields(text: &str) -> Option<Vec<(&str, &str)>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    let text = text.strip_prefix('{')?.strip_suffix('}')?;
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\n' | b'\r' | b'\t' | b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] != b'"' {
            return None;
        }
        let (key, next) = quoted(text, i)?;
        i = next;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\n' | b'\r' | b'\t') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            return None;
        }
        i += 1;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\n' | b'\r' | b'\t') {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        if bytes[i] == b'"' {
            let (value, next) = quoted(text, i)?;
            out.push((key, value));
            i = next;
        } else {
            let start = i;
            while i < bytes.len() && !matches!(bytes[i], b',' | b' ' | b'\n' | b'\r' | b'\t') {
                i += 1;
            }
            out.push((key, &text[start..i]));
        }
    }
    Some(out)
}

fn quoted(text: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some((&text[start + 1..i], i + 1)),
            _ => i += 1,
        }
    }
    None
}

fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next()? {
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            other => out.push(other),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_defaults_to_dark_theme_and_english() {
        let config = parse(r#"{"hotkey_key":44,"save_dir":"","copy_png":true}"#).unwrap();
        assert!(!config.light_theme);
        assert!(!config.show_magnifier);
        assert_eq!(config.lang, Lang::En);
        assert!(config.copy_png);
        assert_eq!(config.hotkey.key, 44);
    }

    #[test]
    fn roundtrip_keeps_fields_and_rejects_garbage() {
        let config = Config {
            hotkey: Hotkey {
                modifiers: 2,
                key: 0x70,
            },
            save_dir: r"C:\Resimler\x".into(),
            copy_png: false,
            include_cursor: true,
            show_magnifier: true,
            run_at_startup: true,
            copy_and_save: true,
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
        assert_eq!(tb.vertical, vec![CaptureToolItem::Arrow, CaptureToolItem::Pen]);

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
        assert_eq!(parsed_messy.capture_toolbar.corner, ToolbarCorner::BottomLeft);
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
}
