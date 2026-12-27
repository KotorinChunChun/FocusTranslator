//! ショートカット設定、旧形式の移行、左右を区別する入力判定。
use crate::config::{Config, KeyRequirement};
use serde::{Deserialize, Serialize};

const MODIFIERS: [[u16; 2]; 4] = [[0xA2, 0xA3], [0xA0, 0xA1], [0xA4, 0xA5], [0x5B, 0x5C]];
pub const DEFAULT_TEXT: &str = "右Ctrl+右Shift+？";
pub const DEFAULT_IMAGE: &str = "右Ctrl+右Shift+￥";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Translate,
    Preview,
    CaptureText,
    CopyText,
    CopyImage,
    Region,
    Continuous,
}

impl Action {
    pub const ALL: [Self; 7] = [
        Self::Translate,
        Self::Preview,
        Self::CaptureText,
        Self::CopyText,
        Self::CopyImage,
        Self::Region,
        Self::Continuous,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Translate => "翻訳（キャプチャ）",
            Self::Preview => "プレビュー",
            Self::CaptureText => "テキストキャプチャ",
            Self::CopyText => "文字コピー",
            Self::CopyImage => "画像コピー",
            Self::Region => "範囲指定",
            Self::Continuous => "継続翻訳",
        }
    }

    pub fn is_hold(self) -> bool {
        matches!(self, Self::Translate | Self::Preview | Self::CaptureText)
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    None,
    Left,
    Right,
    Either,
    Both,
}

impl Side {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Left,
        Self::Right,
        Self::Either,
        Self::Both,
    ];

    // 各ビットは「押していない、左のみ、右のみ、左右同時」の許容状態を表す。
    fn states(self) -> u8 {
        match self {
            Self::None => 1,
            Self::Left => 2,
            Self::Right => 4,
            Self::Either => 14,
            Self::Both => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handling {
    #[default]
    Coexist,
    Override,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Binding {
    pub enabled: bool,
    pub modifiers: [Side; 4],
    pub key: u16,
    // 旧設定で二つの主キーが記録されている場合に、その組を保持する。
    pub second_key: u16,
    pub handling: Handling,
}

impl Binding {
    fn modifiers_match(self, mut down: impl FnMut(u16) -> bool) -> bool {
        self.modifiers
            .iter()
            .zip(MODIFIERS)
            .all(|(side, [left, right])| {
                let pressed = down(left) as u8 | ((down(right) as u8) << 1);
                side.states() & (1 << pressed) != 0
            })
    }

    fn down(self, mut down: impl FnMut(u16) -> bool) -> bool {
        self.enabled
            && (self.key == 0 || down(self.key))
            && (self.second_key == 0 || down(self.second_key))
            && self.modifiers_match(down)
    }

    fn conflicts(self, other: Self) -> bool {
        if !self.enabled || !other.enabled {
            return false;
        }
        if self.key == 0 || other.key == 0 {
            return self.key == other.key && self.modifiers == other.modifiers;
        }
        [self.key, self.second_key]
            .into_iter()
            .any(|key| key != 0 && [other.key, other.second_key].contains(&key))
            && self
                .modifiers
                .iter()
                .zip(other.modifiers)
                .all(|(a, b)| a.states() & b.states() != 0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bindings {
    translate: Binding,
    preview: Binding,
    capture_text: Binding,
    copy_text: Binding,
    copy_image: Binding,
    region: Binding,
    continuous: Binding,
}

impl Bindings {
    pub fn get(self, action: Action) -> Binding {
        match action {
            Action::Translate => self.translate,
            Action::Preview => self.preview,
            Action::CaptureText => self.capture_text,
            Action::CopyText => self.copy_text,
            Action::CopyImage => self.copy_image,
            Action::Region => self.region,
            Action::Continuous => self.continuous,
        }
    }

    pub fn set(&mut self, action: Action, binding: Binding) {
        *match action {
            Action::Translate => &mut self.translate,
            Action::Preview => &mut self.preview,
            Action::CaptureText => &mut self.capture_text,
            Action::CopyText => &mut self.copy_text,
            Action::CopyImage => &mut self.copy_image,
            Action::Region => &mut self.region,
            Action::Continuous => &mut self.continuous,
        } = binding;
    }

    pub fn validated(mut self) -> Result<Self, String> {
        for (index, action) in Action::ALL.into_iter().enumerate() {
            let mut binding = self.get(action);
            if key_name(binding.key).is_none()
                || key_name(binding.second_key).is_none()
                || (binding.second_key != 0
                    && (!action.is_hold() || binding.key == 0 || binding.key == binding.second_key))
            {
                return Err(format!("「{}」のキーを確認してください。", action.label()));
            }
            if binding.key == 0 {
                binding.handling = Handling::Coexist;
                if !action.is_hold() {
                    binding.enabled = false;
                } else if binding.enabled && binding.modifiers == [Side::None; 4] {
                    return Err(format!(
                        "「{}」のキーか修飾キーを選んでください。",
                        action.label()
                    ));
                }
            }
            for &previous in &Action::ALL[..index] {
                if binding.conflicts(self.get(previous)) {
                    return Err(format!(
                        "「{}」と「{}」の割り当てが重複しています。",
                        previous.label(),
                        action.label()
                    ));
                }
            }
            self.set(action, binding);
        }
        Ok(self)
    }

    pub fn from_config(cfg: &Config) -> Self {
        cfg.shortcut_bindings
            .and_then(|bindings| bindings.validated().ok())
            .unwrap_or_else(|| Self::legacy(cfg))
    }

    fn legacy(cfg: &Config) -> Self {
        let translate = legacy_hold([&cfg.hold_key, &cfg.hold_key2]);
        let mut preview = legacy_hold([&cfg.detect_key, &cfg.detect_key2]);
        preview.enabled &= !Config::key_conditions_conflict(
            &cfg.hold_key,
            &cfg.hold_key2,
            &cfg.detect_key,
            &cfg.detect_key2,
        );
        let mut capture_text = legacy_hold([&cfg.text_capture_key, "なし"]);
        capture_text.enabled &= cfg.text_capture_vk() != 0;
        if capture_text.key != 0 {
            capture_text.handling = Handling::Override;
        }
        let (modifiers, key) = cfg.region_hotkey_parsed();
        let region = Binding {
            enabled: true,
            key: key as u16,
            handling: Handling::Override,
            modifiers: [2, 4, 1, 8].map(|value| {
                if modifiers & value != 0 {
                    Side::Either
                } else {
                    Side::None
                }
            }),
            ..Binding::default()
        };
        let text = legacy_copy(&cfg.instant_text_shortcut);
        let image = legacy_copy(&cfg.instant_image_shortcut);
        let mut copy_text = text.unwrap_or_default();
        let mut copy_image = image.unwrap_or_default();
        // 旧版で重複や入力誤りにより無効だった即時コピーを有効化しない。
        if text.is_none()
            || image.is_none()
            || copy_text.conflicts(copy_image)
            || copy_text.conflicts(region)
            || copy_image.conflicts(region)
        {
            copy_text.enabled = false;
            copy_image.enabled = false;
        }
        let mut bindings = Self {
            translate,
            preview,
            capture_text,
            copy_text,
            copy_image,
            region,
            continuous: Binding::default(),
        };
        // 旧版では個別に判定した主キーを、以前の消費順に合わせて解決する。
        let precedence = [
            Action::CopyText,
            Action::CopyImage,
            Action::CaptureText,
            Action::Region,
            Action::Translate,
            Action::Preview,
        ];
        for (index, action) in precedence.into_iter().enumerate() {
            let binding = bindings.get(action);
            if precedence[..index]
                .iter()
                .any(|&other| binding.conflicts(bindings.get(other)))
            {
                bindings.set(
                    action,
                    Binding {
                        enabled: false,
                        ..binding
                    },
                );
            }
        }
        bindings
    }
}

fn legacy_hold(keys: [&str; 2]) -> Binding {
    let mut binding = Binding::default();
    for key in keys {
        let (left, right) = match Config::key_requirement(key) {
            KeyRequirement::Either(left, right) => (left as u16, right as u16),
            KeyRequirement::Single(key) => (key as u16, key as u16),
            KeyRequirement::None => continue,
        };
        if let Some(index) = MODIFIERS.iter().position(|group| group.contains(&left)) {
            let side = if left != right {
                Side::Either
            } else if left == MODIFIERS[index][0] {
                Side::Left
            } else {
                Side::Right
            };
            let previous = binding.modifiers[index];
            if previous == side && side != Side::Either {
                return Binding::default();
            }
            binding.modifiers[index] = if previous == Side::None {
                side
            } else {
                Side::Both
            };
        } else if binding.key == 0 {
            binding.key = left;
        } else if binding.key != left {
            binding.second_key = left;
        } else {
            return Binding::default();
        }
    }
    binding.enabled = binding.key != 0 || binding.modifiers != [Side::None; 4];
    binding
}

fn legacy_copy(value: &str) -> Option<Binding> {
    if matches!(value.trim(), "" | "なし") {
        return Some(Binding::default());
    }
    let value = value.replace('＋', "+");
    let mut parts = value.split('+').map(str::trim);
    let key = parse_key(parts.next_back()?)?;
    let mut binding = Binding {
        enabled: true,
        key,
        handling: Handling::Override,
        ..Binding::default()
    };
    for part in parts {
        let part = part.to_ascii_lowercase();
        let (side, family) = if let Some(value) = part.strip_prefix('左') {
            (Side::Left, value)
        } else if let Some(value) = part.strip_prefix('右') {
            (Side::Right, value)
        } else if part != "win" && (part.starts_with('l') || part.starts_with('r')) {
            (
                if part.starts_with('l') {
                    Side::Left
                } else {
                    Side::Right
                },
                &part[1..],
            )
        } else {
            (Side::Either, part.as_str())
        };
        let index = match family {
            "ctrl" | "control" => 0,
            "shift" => 1,
            "alt" => 2,
            "win" => 3,
            _ => return None,
        };
        if binding.modifiers[index] != Side::None {
            return None;
        }
        binding.modifiers[index] = side;
    }
    (key != 0 && binding.modifiers != [Side::None; 4]).then_some(binding)
}

// SSCapture と同じく、表示名と Win32 の物理入力を別に扱う。
const SPECIAL_KEYS: &[(u16, &str)] = &[
    (0x08, "Backspace"),
    (0x09, "Tab"),
    (0x0C, "Clear"),
    (0x0D, "Enter"),
    (0x13, "Pause"),
    (0x14, "Caps Lock／英数"),
    (0x15, "カタカナ／ひらがな"),
    (0x19, "漢字"),
    (0x1C, "変換"),
    (0x1D, "無変換"),
    (0x20, "Space"),
    (0x21, "Page Up"),
    (0x22, "Page Down"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "←（左）"),
    (0x26, "↑（上）"),
    (0x27, "→（右）"),
    (0x28, "↓（下）"),
    (0x2C, "Print Screen"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x5D, "メニュー"),
    (0x6A, "テンキー ×"),
    (0x6B, "テンキー ＋"),
    (0x6C, "テンキー 区切り"),
    (0x6D, "テンキー −"),
    (0x6E, "テンキー ."),
    (0x6F, "テンキー ÷"),
    (0x90, "Num Lock"),
    (0x91, "Scroll Lock"),
    (0xA6, "ブラウザー 戻る"),
    (0xA7, "ブラウザー 進む"),
    (0xAD, "音量 ミュート"),
    (0xAE, "音量 −"),
    (0xAF, "音量 ＋"),
    (0xB0, "次のトラック"),
    (0xB1, "前のトラック"),
    (0xB2, "メディア 停止"),
    (0xB3, "再生／一時停止"),
    (0xF3, "半角／全角"),
];
const SYMBOL_KEYS: &[(u16, &str)] = &[
    (0xBA, ":"),
    (0xBB, ";"),
    (0xBC, ","),
    (0xBD, "-"),
    (0xBE, "."),
    (0xBF, "？"),
    (0xC0, "@"),
    (0xDB, "["),
    (0xDC, "￥"),
    (0xDD, "]"),
    (0xDE, "^"),
    (0xDF, "OEM 8"),
    (0xE2, "ろ／\\"),
];

pub fn key_name(key: u16) -> Option<String> {
    match key {
        0 => Some("なし".into()),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key.into()).map(|ch| ch.to_string()),
        0x60..=0x69 => Some(format!("テンキー {}", key - 0x60)),
        0x70..=0x87 => Some(format!("F{}", key - 0x70 + 1)),
        _ => SPECIAL_KEYS
            .iter()
            .chain(SYMBOL_KEYS)
            .find_map(|&(vk, name)| (vk == key).then(|| name.to_owned())),
    }
}

/// OEMキーの見た目は現在の入力配列に合わせ、設定値には従来の仮想キーコードを保存する。
pub fn key_display(
    key: u16,
    layout: windows::Win32::UI::Input::KeyboardAndMouse::HKL,
) -> Option<String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyExW};
    let name = key_name(key)?;
    if !SYMBOL_KEYS.iter().any(|&(vk, _)| vk == key) || matches!(key, 0xBF | 0xDC | 0xE2) {
        return Some(name);
    }
    let mapped = unsafe { MapVirtualKeyExW(key.into(), MAPVK_VK_TO_CHAR, Some(layout)) } & 0xffff;
    Some(
        char::from_u32(mapped)
            .filter(|ch| !ch.is_control())
            .map_or(name, |ch| ch.to_string()),
    )
}

fn parse_key(value: &str) -> Option<u16> {
    match value.to_ascii_uppercase().as_str() {
        "?" | "？" | "/" => Some(0xBF),
        "¥" | "￥" | "\\" => Some(0xDC),
        value if value.len() == 1 && value.as_bytes()[0].is_ascii_alphanumeric() => {
            Some(value.as_bytes()[0].into())
        }
        value => value
            .strip_prefix('F')
            .and_then(|n| n.parse::<u16>().ok())
            .filter(|n| (1..=24).contains(n))
            .map(|n| 0x70 + n - 1),
    }
}

pub fn primary_keys() -> impl Iterator<Item = u16> {
    std::iter::once(0)
        .chain(0x41..=0x5A)
        .chain(0x30..=0x39)
        .chain(0x70..=0x87)
        .chain(SPECIAL_KEYS.iter().map(|&(vk, _)| vk))
        .chain(0x60..=0x69)
        .chain(SYMBOL_KEYS.iter().map(|&(vk, _)| vk))
}

/// 日本語配列の記号と、左右を区別しないコードで届いた修飾キーを補正する。
pub fn hook_key(vk: u16, scan: u32, extended: bool) -> u16 {
    match (vk, scan, extended) {
        (0x10, 0x2A, _) => 0xA0,
        (0x10, 0x36, _) => 0xA1,
        (0x11, 0x1D, false) => 0xA2,
        (0x11, 0x1D, true) => 0xA3,
        (0x12, 0x38, false) => 0xA4,
        (0x12, 0x38, true) => 0xA5,
        (0xF3 | 0xF4, 0x29, false) => 0xF3,
        (0xF0, 0x3A, false) => 0x14,
        (0xF2, 0x70, false) => 0x15,
        // E0 35 はテンキーの÷なので別キーに保つ。
        (0x00 | 0xBF | 0xE5, 0x35, false) => 0xBF,
        (0x00 | 0xDC | 0xE2 | 0xFF | 0xE5, 0x7D, false) => 0xDC,
        (0x00 | 0xDC | 0xE2 | 0xFF | 0xE5, 0x73, false) => 0xE2,
        _ => vk,
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct KeyEvent {
    pub swallow: bool,
    pub trigger: Option<Action>,
    pub text_capture: Option<bool>,
}

pub struct Keyboard {
    pub bindings: Bindings,
    down: [bool; 256],
    consumed: [bool; 256],
    text_held: bool,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            bindings: Bindings::default(),
            down: [false; 256],
            consumed: [false; 256],
            text_held: false,
        }
    }
}

impl Keyboard {
    pub fn held(&self, action: Action) -> bool {
        self.bindings
            .get(action)
            .down(|key| self.down[key as usize])
    }

    pub fn selected_keys_held(&self, action: Action) -> bool {
        let mut binding = self.bindings.get(action);
        // コピー中に追加された修飾キーを先に離しても、翻訳のキーを離すまで待つ。
        for (side, [left, right]) in binding.modifiers.iter_mut().zip(MODIFIERS) {
            if *side == Side::None && (self.down[left as usize] || self.down[right as usize]) {
                *side = Side::Either;
            }
        }
        binding.down(|key| self.down[key as usize])
    }

    pub fn system_held(bindings: Bindings, action: Action, down: impl FnMut(u16) -> bool) -> bool {
        bindings.get(action).down(down)
    }

    pub fn armed(&self) -> bool {
        [
            Action::CopyText,
            Action::CopyImage,
            Action::Region,
            Action::Continuous,
        ]
        .into_iter()
        .any(|action| {
            let binding = self.bindings.get(action);
            binding.enabled
                && binding.modifiers != [Side::None; 4]
                && binding.modifiers_match(|key| self.down[key as usize])
        })
    }

    pub fn configure(&mut self, bindings: Bindings) {
        self.bindings = bindings;
        // 新しい設定を適用した瞬間に、既に押してあるキーからコピー操作を開始しない。
        self.text_held = self.held(Action::CaptureText);
    }

    pub fn event(&mut self, vk: u16, up: bool, allow_copy: bool) -> KeyEvent {
        let index = vk as usize;
        if index >= self.down.len() {
            return KeyEvent::default();
        }
        let was_down = std::mem::replace(&mut self.down[index], !up);
        let mut output = KeyEvent::default();
        if up {
            output.swallow = std::mem::take(&mut self.consumed[index]);
        } else if was_down {
            output.swallow = self.consumed[index];
        } else {
            for action in Action::ALL {
                if !allow_copy && matches!(action, Action::CopyText | Action::CopyImage) {
                    continue;
                }
                let binding = self.bindings.get(action);
                if vk == binding.key && self.held(action) {
                    output.swallow = binding.handling == Handling::Override;
                    if !action.is_hold() {
                        output.trigger = Some(action);
                    }
                    break;
                }
            }
            self.consumed[index] = output.swallow;
        }
        let now_text_held = self.held(Action::CaptureText);
        if std::mem::replace(&mut self.text_held, now_text_held) != now_text_held {
            output.text_capture = Some(now_text_held);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_key_conflict_and_repeat() {
        let mut b = Bindings::from_config(&Config::default());
        assert!(!b.get(Action::Continuous).enabled);
        b.set(Action::Continuous, b.get(Action::Region));
        assert!(b.validated().is_err());
        b.set(
            Action::Continuous,
            Binding {
                enabled: true,
                key: 0x78,
                ..Default::default()
            },
        );
        let b = b.validated().unwrap();
        let mut k = Keyboard::default();
        k.configure(b);
        assert_eq!(k.event(0x78, false, true).trigger, Some(Action::Continuous));
        assert!(k.event(0x78, false, true).trigger.is_none());
        k.event(0x78, true, true);
        assert_eq!(k.event(0x78, false, true).trigger, Some(Action::Continuous));
    }

    #[test]
    fn instant_copy_normalizes_jis_scans_without_merging_the_keypad() {
        assert_eq!(hook_key(0x10, 0x36, false), 0xA1);
        assert_eq!(hook_key(0x11, 0x1D, true), 0xA3);
        assert_eq!(hook_key(0xE5, 0x35, false), 0xBF);
        assert_eq!(hook_key(0xE2, 0x7D, false), 0xDC);
        assert_eq!(hook_key(0xDC, 0x73, false), 0xE2);
        assert_eq!(hook_key(0x6F, 0x35, true), 0x6F);
        assert_eq!(hook_key(0xF4, 0x29, false), 0xF3);
        assert_eq!(hook_key(0xF2, 0x70, false), 0x15);
        let mut keyboard = Keyboard::default();
        keyboard.configure(Bindings::from_config(&Config::default()));
        keyboard.event(hook_key(0x11, 0x1D, true), false, true);
        keyboard.event(hook_key(0x10, 0x36, false), false, true);
        assert_eq!(
            keyboard
                .event(hook_key(0xE5, 0x35, false), false, true)
                .trigger,
            Some(Action::CopyText)
        );
        assert_eq!(
            keyboard
                .event(hook_key(0xE2, 0x7D, false), false, true)
                .trigger,
            Some(Action::CopyImage)
        );
    }

    #[test]
    fn instant_copy_key_catalog_has_unique_codes_and_reserves_escape() {
        use std::collections::BTreeSet;
        let codes: Vec<_> = primary_keys().collect();
        assert_eq!(codes.len(), codes.iter().collect::<BTreeSet<_>>().len());
        assert!(!codes.contains(&0x1B));
        assert!(codes.iter().all(|&vk| key_name(vk).is_some()));
        for key in [
            0x09, 0x0D, 0x1C, 0x20, 0x25, 0x2C, 0x2E, 0x60, 0x6F, 0xBF, 0xDC, 0xE2,
        ] {
            assert!(codes.contains(&key), "{key:X}");
        }
    }

    #[test]
    fn shortcut_layout_restores_old_bindings_without_enabling_preview() {
        let cfg: Config = serde_json::from_str(
            r#"{
            "hold_key":"RCtrl", "hold_key2":"なし", "detect_key":"なし",
            "text_capture_key":"F8", "instant_text_shortcut":"右Ctrl+右Shift+？",
            "instant_image_shortcut":"RCtrl+RShift+\\", "region_hotkey":"Ctrl+Alt+Shift+T"
        }"#,
        )
        .unwrap();
        let bindings = Bindings::from_config(&cfg).validated().unwrap();
        let translation = bindings.get(Action::Translate);
        assert_eq!(
            translation.modifiers,
            [Side::Right, Side::None, Side::None, Side::None]
        );
        assert_eq!(translation.handling, Handling::Coexist);
        assert!(!bindings.get(Action::Preview).enabled);
        assert_eq!(bindings.get(Action::CaptureText).key, 0x77);
        assert_eq!(bindings.get(Action::CopyText).key, 0xBF);
        assert_eq!(bindings.get(Action::CopyImage).key, 0xDC);
        assert_eq!(
            bindings.get(Action::Region).modifiers,
            [Side::Either, Side::Either, Side::Either, Side::None]
        );
    }

    #[test]
    fn shortcut_layout_migrates_dual_modifiers_two_primary_keys_and_disabled_duplicates() {
        let config = Config {
            hold_key: "Ctrl".into(),
            hold_key2: "RCtrl".into(),
            detect_key: "F9".into(),
            detect_key2: "F10".into(),
            text_capture_key: "F9".into(),
            ..Config::default()
        };
        let bindings = Bindings::from_config(&config).validated().unwrap();
        assert_eq!(bindings.get(Action::Translate).modifiers[0], Side::Both);
        assert_eq!(
            (
                bindings.get(Action::Preview).key,
                bindings.get(Action::Preview).second_key
            ),
            (0x78, 0x79)
        );
        assert!(!bindings.get(Action::CaptureText).enabled);
        assert_eq!(bindings.get(Action::CaptureText).key, 0x78);
    }

    #[test]
    fn shortcut_layout_keeps_disabled_choices_and_new_values_on_reload() {
        let mut bindings = Bindings::from_config(&Config::default());
        let image = Binding {
            enabled: false,
            key: 0x78,
            modifiers: [Side::Left, Side::Both, Side::None, Side::Right],
            handling: Handling::Coexist,
            ..Binding::default()
        };
        bindings.set(Action::CopyImage, image);
        let cfg = Config {
            shortcut_bindings: Some(bindings),
            ..Config::default()
        };
        let cfg: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(Bindings::from_config(&cfg).get(Action::CopyImage), image);
    }

    #[test]
    fn shortcut_layout_validates_overlap_and_modifier_only_holds() {
        let mut values = Bindings::from_config(&Config::default());
        let text = values.get(Action::CopyText);
        values.set(
            Action::CopyImage,
            Binding {
                modifiers: [Side::Either, Side::Right, Side::None, Side::None],
                ..text
            },
        );
        assert!(values.validated().is_err());
        let other_side = Binding {
            modifiers: [Side::Left, Side::Right, Side::None, Side::None],
            ..text
        };
        values.set(Action::CopyImage, other_side);
        assert!(values.validated().is_ok());
        values.set(
            Action::Preview,
            Binding {
                enabled: true,
                ..Binding::default()
            },
        );
        assert!(values.validated().is_err());
        values.set(
            Action::Preview,
            Binding {
                modifiers: [Side::Both, Side::None, Side::None, Side::None],
                key: 0,
                enabled: true,
                handling: Handling::Override,
                ..Binding::default()
            },
        );
        assert_eq!(
            values.validated().unwrap().get(Action::Preview).handling,
            Handling::Coexist
        );
    }

    #[test]
    fn shortcut_layout_hook_handles_both_copy_keys_release_and_modes() {
        let mut bindings = Bindings::from_config(&Config::default());
        bindings.set(
            Action::CopyImage,
            Binding {
                handling: Handling::Coexist,
                ..bindings.get(Action::CopyImage)
            },
        );
        let mut keys = Keyboard::default();
        keys.configure(bindings);
        assert!(!keys.event(0xA3, false, true).swallow);
        assert!(keys.held(Action::Translate));
        assert!(!keys.armed());
        keys.event(0xA0, false, true);
        assert!(!keys.armed());
        assert_eq!(keys.event(0xBF, false, true), KeyEvent::default());
        keys.event(0xBF, true, true);
        keys.event(0xA0, true, true);
        keys.event(0xA1, false, true);
        assert!(keys.armed());
        assert!(keys.selected_keys_held(Action::Translate));
        assert_eq!(
            keys.event(0xBF, false, true),
            KeyEvent {
                swallow: true,
                trigger: Some(Action::CopyText),
                text_capture: None
            }
        );
        assert!(keys.event(0xBF, false, true).trigger.is_none());
        assert!(keys.event(0xBF, true, true).swallow);
        assert_eq!(
            keys.event(0xDC, false, true),
            KeyEvent {
                trigger: Some(Action::CopyImage),
                ..KeyEvent::default()
            }
        );
        assert!(!keys.event(0xDC, true, true).swallow);
        keys.event(0xA1, true, true);
        keys.event(0xA3, true, true);
        assert!(!keys.selected_keys_held(Action::Translate));
    }

    #[test]
    fn shortcut_layout_hook_preserves_f8_and_region_and_honors_modifier_release() {
        let mut keys = Keyboard::default();
        keys.configure(Bindings::from_config(&Config::default()));
        assert_eq!(keys.event(0x77, false, true).text_capture, Some(true));
        assert!(keys.event(0x77, false, true).text_capture.is_none());
        let stop = keys.event(0x77, true, true);
        assert!(stop.swallow);
        assert_eq!(stop.text_capture, Some(false));
        for vk in [0xA2, 0xA0, 0xA4] {
            keys.event(vk, false, true);
        }
        assert_eq!(
            keys.event(b'T'.into(), false, true).trigger,
            Some(Action::Region)
        );
        assert!(keys.event(b'T'.into(), true, true).swallow);
        for vk in [0xA2, 0xA0, 0xA4] {
            keys.event(vk, true, true);
        }

        let mut bindings = keys.bindings;
        bindings.set(
            Action::CaptureText,
            Binding {
                enabled: true,
                key: 0x78,
                modifiers: [Side::Right, Side::None, Side::None, Side::None],
                handling: Handling::Override,
                ..Binding::default()
            },
        );
        keys.configure(bindings);
        keys.event(0xA3, false, true);
        assert_eq!(keys.event(0x78, false, true).text_capture, Some(true));
        assert_eq!(keys.event(0xA3, true, true).text_capture, Some(false));
        assert!(keys.event(0x78, true, true).swallow);
    }
}
