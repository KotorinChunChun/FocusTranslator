// 表示用の訳とエンジン名は常に一緒に保持する。認証情報や画像は含めない。
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Translation {
    pub text: String,
    pub engine: String,
    pub profile: Option<String>,
    pub detail: Option<String>,
    pub heading: Option<String>,
    pub badge: Option<String>,
    pub source_lang: String,
    pub target_lang: String,
}

#[derive(Default)]
pub(crate) struct Results {
    pub current: Option<Translation>,
    other: Option<Translation>,
    older: bool,
}

impl Results {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn text(&self) -> Option<&str> {
        self.current.as_ref().map(|r| r.text.as_str())
    }

    pub fn engine(&self) -> &str {
        self.current.as_ref().map_or("", |r| &r.engine)
    }

    pub fn accept(&mut self, result: Translation) -> bool {
        if result.text.trim().is_empty() {
            self.failed();
            return false;
        }
        if self.current.as_ref() == Some(&result) {
            return true;
        }
        self.other = self.current.take().filter(|old| {
            let new = &result;
            !old.text.trim().is_empty()
                && old.heading.is_none()
                && new.heading.is_none()
                && old.source_lang == new.source_lang
                && old.target_lang == new.target_lang
        });
        self.current = Some(result);
        self.older = false;
        true
    }

    pub fn failed(&mut self) {
        // 初回失敗時にも空の訳欄を残して別のエンジンを選べるようにする。
        self.current.get_or_insert_with(Translation::default);
    }

    pub fn toggle_label(&self) -> Option<&'static str> {
        self.other
            .as_ref()
            .map(|_| if self.older { "次の訳" } else { "前の訳" })
    }

    pub fn toggle(&mut self) -> bool {
        if self.other.is_none() {
            return false;
        }
        std::mem::swap(&mut self.current, &mut self.other);
        self.older = !self.older;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(engine: &str, text: &str) -> Translation {
        Translation {
            engine: engine.into(),
            text: text.into(),
            source_lang: "en".into(),
            target_lang: "ja".into(),
            ..Default::default()
        }
    }

    #[test]
    fn failure_keeps_text_and_profile() {
        let mut r = Results::default();
        let mut old = sample("llm", "反転");
        old.profile = Some("翻訳A".into());
        r.accept(old);
        r.failed();
        r.accept(sample("local", "  "));
        assert_eq!(r.text(), Some("反転"));
        assert_eq!(r.engine(), "llm");
        assert_eq!(r.current.unwrap().profile.as_deref(), Some("翻訳A"));
    }

    #[test]
    fn restore_and_return_without_new_request() {
        let mut r = Results::default();
        r.accept(sample("local", "鏡"));
        r.accept(sample("llm", "反転"));
        assert_eq!(r.toggle_label(), Some("前の訳"));
        assert!(r.toggle());
        assert_eq!(r.text(), Some("鏡"));
        assert_eq!(r.engine(), "local");
        assert_eq!(r.toggle_label(), Some("次の訳"));
        assert!(r.toggle());
        assert_eq!(r.text(), Some("反転"));
        r.failed();
        assert!(r.toggle());
        assert_eq!(r.text(), Some("鏡"));
    }

    #[test]
    fn bounded_and_reset_on_new_input() {
        let mut r = Results::default();
        r.failed();
        assert_eq!(r.text(), Some(""));
        r.accept(sample("local", "一"));
        assert!(!r.toggle());
        r.accept(sample("local", "二"));
        r.accept(sample("local", "三"));
        assert!(r.toggle());
        assert_eq!(r.text(), Some("二"));
        r.clear();
        assert_eq!(r.text(), None);
        assert!(!r.toggle());
    }

    #[test]
    fn no_history_for_duplicate_decode_or_changed_language() {
        let mut r = Results::default();
        r.accept(sample("local", "一"));
        r.accept(sample("local", "一"));
        assert!(!r.toggle());
        let mut changed = sample("local", "one");
        changed.target_lang = "en".into();
        r.accept(changed);
        assert!(!r.toggle());
        r.accept(Translation {
            heading: Some("変換".into()),
            text: "海".into(),
            ..Default::default()
        });
        assert!(!r.toggle());
    }
}
