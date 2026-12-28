//! 表示順や候補数に依存せず、元の処理と選択した項目を対応付ける。
use super::{OCR_KEYS, OCR_LABELS, TR_KEYS, TR_LABELS};
use crate::config::Config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Ocr,
    Translate,
    Explain,
}
pub const GROUPS: [Group; 3] = [Group::Ocr, Group::Translate, Group::Explain];
pub const MORE: usize = 134;
pub const INPUT: usize = 137;
const EXTENDED: usize = 65536;

impl Group {
    pub fn more(self) -> usize {
        MORE + self as usize
    }
    pub fn from_more(id: usize) -> Option<Self> {
        GROUPS.get(id.checked_sub(MORE)?).copied()
    }
    // 従来の小さなIDを維持。範囲を超えた候補はUIAノードや他行と共有しない。
    pub fn chip(self, index: usize) -> usize {
        match self {
            Self::Ocr if index < 10 => index,
            Self::Translate if index < 90 => 10 + index,
            Self::Explain if index < 50 => 150 + index,
            _ => EXTENDED + index * 3 + self as usize,
        }
    }
    pub fn decode(id: usize) -> Option<(Self, usize)> {
        match id {
            0..10 => Some((Self::Ocr, id)),
            10..100 => Some((Self::Translate, id - 10)),
            150..200 => Some((Self::Explain, id - 150)),
            EXTENDED.. => Some((GROUPS[(id - EXTENDED) % 3], (id - EXTENDED) / 3)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultView {
    pub all: bool,
    pub expanded: bool,
    pub favorites: [Vec<String>; 3],
}
impl Default for ResultView {
    fn default() -> Self {
        Self {
            all: false,
            expanded: false,
            favorites: [vec!["win".into()], vec!["local".into()], vec![]],
        }
    }
}
impl ResultView {
    pub fn toggle(&mut self, g: Group, key: String) {
        let list = &mut self.favorites[g as usize];
        if list.contains(&key) {
            list.retain(|v| v != &key)
        } else {
            list.insert(0, key)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Choice {
    pub key: String,
    pub label: String,
    pub available: bool,
    pub active: bool,
    pub profile: bool,
    pub rank: Option<usize>,
}
impl Choice {
    pub fn saved_key(&self) -> String {
        if self.profile {
            format!("profile:{}", self.key)
        } else {
            self.key.clone()
        }
    }
    pub fn reason(&self) -> Option<&'static str> {
        if self.available {
            return None;
        }
        Some(match self.key.as_str() {
            "oneocr" => "OneOCR が未導入です",
            "paddle" => "PaddleOCR のモデルが未導入です",
            "local" => "ONNX 翻訳モデルが未導入です",
            _ => "API キーが未設定です",
        })
    }
}
pub fn choices(cfg: &Config, g: Group, active: &str, profile: bool, ready: &[&str]) -> Vec<Choice> {
    let (keys, labels): (&[&str], &[&str]) = match g {
        Group::Ocr => (&OCR_KEYS, &OCR_LABELS),
        Group::Translate => (&TR_KEYS, &TR_LABELS),
        Group::Explain => (&[], &[]),
    };
    let fixed = keys
        .iter()
        .zip(labels)
        .filter(|(key, _)| **key != "llm")
        .map(|(&key, &label)| (key, label, false, cfg.engine_available(key)));
    let profiles = ready.iter().map(|&name| (name, name, true, true));
    let fav = &cfg.result_view.favorites[g as usize];
    fixed
        .chain(profiles)
        .map(|(key, label, is_profile, available)| {
            let mut row = Choice {
                key: key.into(),
                label: label.into(),
                available,
                active: active == key && profile == is_profile,
                profile: is_profile,
                rank: None,
            };
            let saved = row.saved_key();
            row.rank = fav.iter().position(|value| value == &saved);
            row
        })
        .collect()
}
pub fn visible(rows: &[Choice], all: bool) -> Vec<usize> {
    if all {
        return (0..rows.len()).collect();
    }
    let mut indices: Vec<_> = (0..rows.len())
        .filter(|&i| rows[i].active || rows[i].rank.is_some())
        .collect();
    indices.sort_by_key(|&i| (!rows[i].active, rows[i].rank));
    if indices.is_empty()
        && let Some(i) = rows.iter().position(|r| r.available)
    {
        indices.push(i)
    }
    indices
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn many_profiles_never_dispatch_to_another_row() {
        let mut seen = std::collections::HashSet::new();
        for g in GROUPS {
            for i in 0..300 {
                let id = g.chip(i);
                assert!(seen.insert(id));
                assert_eq!(Group::decode(id), Some((g, i)));
            }
            assert!(Group::decode(g.more()).is_none());
        }
        for id in [100, 130, 137, 200, 455] {
            assert!(Group::decode(id).is_none())
        }
    }
    #[test]
    fn legacy_config_and_per_row_favorites() {
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        let g = Group::Explain;
        assert!(!cfg.result_view.all);
        cfg.result_view.toggle(g, "profile:local".into());
        cfg.result_view.toggle(g, "profile:second".into());
        let saved = serde_json::to_string(&cfg).unwrap();
        let restored: Config = serde_json::from_str(&saved).unwrap();
        let rows = choices(
            &restored,
            g,
            "active",
            true,
            &["local", "active", "other", "second"],
        );
        assert_eq!(visible(&rows, false), [1, 3, 0]);
        assert_eq!(visible(&rows, true), [0, 1, 2, 3]);
        assert_eq!(cfg.result_view.favorites[1], ["local"]);
        cfg.result_view.toggle(g, "profile:local".into());
        let rows = choices(&cfg, g, "second", true, &["second", "local"]);
        assert_eq!(visible(&rows, false), [0]);
        assert!(visible(&[], false).is_empty());
    }
}
