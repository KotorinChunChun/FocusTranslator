//! 左右を区別する即時コピー用ショートカット。
use crate::config::{Config, KeyRequirement};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_OEM_2, VK_OEM_5, VK_RCONTROL, VK_RMENU,
    VK_RSHIFT, VK_RWIN,
};

const MODIFIERS: [[usize; 2]; 4] = [
    [VK_LCONTROL.0 as usize, VK_RCONTROL.0 as usize],
    [VK_LSHIFT.0 as usize, VK_RSHIFT.0 as usize],
    [VK_LMENU.0 as usize, VK_RMENU.0 as usize],
    [VK_LWIN.0 as usize, VK_RWIN.0 as usize],
];

pub const DEFAULT_TEXT: &str = "右Ctrl+右Shift+？";
pub const DEFAULT_IMAGE: &str = "右Ctrl+右Shift+￥";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shortcut {
    key: usize,
    modifiers: [u8; 4],
}

impl Shortcut {
    fn parse(value: &str) -> Result<Option<Self>, &'static str> {
        let value = value.trim();
        if matches!(value, "" | "なし") {
            return Ok(None);
        }
        let value = value.replace('＋', "+");
        let mut parts = value.split('+').map(str::trim);
        let key = parts
            .next_back()
            .and_then(Self::key_code)
            .ok_or("キーを確認してください")?;
        let mut modifiers = [0; 4];
        for part in parts {
            let canonical = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => "Ctrl",
                "shift" => "Shift",
                "alt" => "Alt",
                "win" => "Win",
                "lctrl" | "左ctrl" => "LCtrl",
                "rctrl" | "右ctrl" => "RCtrl",
                "lshift" | "左shift" => "LShift",
                "rshift" | "右shift" => "RShift",
                "lalt" | "左alt" => "LAlt",
                "ralt" | "右alt" => "RAlt",
                "lwin" | "左win" => "LWin",
                "rwin" | "右win" => "RWin",
                _ => return Err("修飾キーを確認してください"),
            };
            let (left, right) = match Config::key_requirement(canonical) {
                KeyRequirement::Single(vk) => (vk as usize, vk as usize),
                KeyRequirement::Either(left, right) => (left as usize, right as usize),
                KeyRequirement::None => return Err("修飾キーを確認してください"),
            };
            let i = MODIFIERS
                .iter()
                .position(|keys| keys.contains(&left))
                .unwrap();
            if modifiers[i] != 0 {
                return Err("同じ種類の修飾キーは一つにしてください");
            }
            modifiers[i] =
                (MODIFIERS[i][0] == left) as u8 | (((MODIFIERS[i][1] == right) as u8) << 1);
        }
        if modifiers == [0; 4] {
            return Err("Ctrl、Shift、Alt、Winのいずれかを付けてください");
        }
        Ok(Some(Self { key, modifiers }))
    }

    fn key_code(value: &str) -> Option<usize> {
        match value.to_ascii_uppercase().as_str() {
            "?" | "？" | "/" => Some(VK_OEM_2.0 as usize),
            "¥" | "￥" | "\\" => Some(VK_OEM_5.0 as usize),
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
                Some(key.as_bytes()[0] as usize)
            }
            key => key
                .strip_prefix('F')
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| (1..=24).contains(n))
                .map(|n| 0x70 + n - 1),
        }
    }

    fn matches(self, down: &[bool; 256]) -> bool {
        self.modifiers
            .iter()
            .zip(MODIFIERS)
            .all(|(&wanted, [left, right])| {
                let held = down[left] as u8 | ((down[right] as u8) << 1);
                if wanted == 3 {
                    held != 0
                } else {
                    held == wanted
                }
            })
    }

    fn overlaps(self, other: Self) -> bool {
        self.key == other.key
            && self
                .modifiers
                .iter()
                .zip(other.modifiers)
                .all(|(&a, b)| a == b || (a != 0 && b != 0 && (a == 3 || b == 3)))
    }

    fn overlaps_region(self, (mods, key): (u32, u32)) -> bool {
        self.key == key as usize
            && self
                .modifiers
                .iter()
                .zip([2u32, 4, 1, 8])
                .all(|(&wanted, flag)| (wanted != 0) == (mods & flag != 0))
    }
}

#[derive(Clone, Copy, Default)]
pub struct Shortcuts {
    text: Option<Shortcut>,
    image: Option<Shortcut>,
}

impl Shortcuts {
    pub fn parse(text: &str, image: &str, region: (u32, u32)) -> Result<Self, &'static str> {
        let text = Shortcut::parse(text)?;
        let image = Shortcut::parse(image)?;
        if text
            .zip(image)
            .is_some_and(|(text, image)| text.overlaps(image))
        {
            return Err("文字コピーと画像コピーのキーが重複しています");
        }
        if [text, image]
            .into_iter()
            .flatten()
            .any(|key| key.overlaps_region(region))
        {
            return Err("範囲指定とコピーのキーが重複しています");
        }
        Ok(Self { text, image })
    }
}

pub struct Keyboard {
    pub shortcuts: Shortcuts,
    down: [bool; 256],
    consumed: [bool; 256],
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            shortcuts: Shortcuts::default(),
            down: [false; 256],
            consumed: [false; 256],
        }
    }
}

impl Keyboard {
    pub fn armed(&self) -> bool {
        [self.shortcuts.text, self.shortcuts.image]
            .into_iter()
            .flatten()
            .any(|key| key.matches(&self.down))
    }

    /// 押し始めだけ発火し、そのキーのリピートと解放も同じショートカットが消費する。
    pub fn event(&mut self, vk: usize, up: bool, enabled: bool) -> (bool, Option<Kind>) {
        if vk >= self.down.len() {
            return (false, None);
        }
        let was_down = std::mem::replace(&mut self.down[vk], !up);
        if up {
            return (std::mem::take(&mut self.consumed[vk]), None);
        }
        if was_down {
            return (self.consumed[vk], None);
        }
        let found = [
            (Kind::Text, self.shortcuts.text),
            (Kind::Image, self.shortcuts.image),
        ]
        .into_iter()
        .find_map(|(kind, key)| {
            key.filter(|key| enabled && key.key == vk && key.matches(&self.down))
                .map(|_| kind)
        });
        self.consumed[vk] = found.is_some();
        (found.is_some(), found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_copy_defaults_support_saved_configs_and_both_japanese_keys() {
        let config: Config = serde_json::from_str(r#"{"hold_key":"RCtrl"}"#).unwrap();
        assert_eq!(
            (config.hold_key.as_str(), config.hold_key2.as_str()),
            ("RCtrl", "なし")
        );
        let mut keyboard = Keyboard {
            shortcuts: Shortcuts::parse(
                &config.instant_text_shortcut,
                &config.instant_image_shortcut,
                config.region_hotkey_parsed(),
            )
            .unwrap(),
            ..Keyboard::default()
        };

        assert_eq!(
            keyboard.event(VK_RCONTROL.0 as usize, false, true),
            (false, None)
        );
        assert!(!keyboard.armed());
        keyboard.event(VK_LSHIFT.0 as usize, false, true);
        assert!(!keyboard.armed());
        let text = VK_OEM_2.0 as usize;
        let image = VK_OEM_5.0 as usize;
        assert_eq!(keyboard.event(text, false, true), (false, None));
        keyboard.event(text, true, true);
        keyboard.event(VK_LSHIFT.0 as usize, true, true);
        keyboard.event(VK_RSHIFT.0 as usize, false, true);
        assert!(keyboard.armed());

        assert_eq!(keyboard.event(text, false, true), (true, Some(Kind::Text)));
        assert_eq!(keyboard.event(text, false, true), (true, None));
        assert_eq!(keyboard.event(text, true, true), (true, None));
        assert_eq!(
            keyboard.event(image, false, true),
            (true, Some(Kind::Image))
        );
        keyboard.event(VK_RSHIFT.0 as usize, true, true);
        assert_eq!(keyboard.event(image, true, true), (true, None));
        assert!(!keyboard.armed());
    }

    #[test]
    fn instant_copy_checks_assigned_keys_and_preserves_custom_settings() {
        let region = (0x07, b'T' as u32);
        assert!(Shortcuts::parse("Ctrl+RShift+?", "右Ctrl+右Shift+？", region).is_err());
        assert!(Shortcuts::parse("右Ctrl+右Alt+右Shift+T", "なし", region).is_err());
        assert!(Shortcuts::parse("不明+F10", "", region).is_err());
        assert!(Shortcuts::parse("Ctrl+RCtrl+F10", "", region).is_err());

        let cfg = Config {
            instant_text_shortcut: "左Ctrl+Alt+F10".into(),
            instant_image_shortcut: "なし".into(),
            ..Config::default()
        };
        let cfg: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        let mut keyboard = Keyboard {
            shortcuts: Shortcuts::parse(
                &cfg.instant_text_shortcut,
                &cfg.instant_image_shortcut,
                region,
            )
            .unwrap(),
            ..Keyboard::default()
        };
        keyboard.event(VK_LCONTROL.0 as usize, false, true);
        keyboard.event(VK_LMENU.0 as usize, false, true);
        assert_eq!(keyboard.event(0x79, false, false), (false, None));
        assert_eq!(keyboard.event(0x79, false, true), (false, None));
        keyboard.event(0x79, true, true);
        keyboard.event(VK_RSHIFT.0 as usize, false, true);
        assert_eq!(keyboard.event(0x79, false, true), (false, None));
        keyboard.event(0x79, true, true);
        keyboard.event(VK_RSHIFT.0 as usize, true, true);
        assert_eq!(keyboard.event(0x79, false, true), (true, Some(Kind::Text)));
    }
}
