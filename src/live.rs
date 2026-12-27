//! 固定領域の監視。ウィンドウ操作はUI側、取得と推論は別々に直列化する。
use crate::{
    capture,
    config::{ApiProfile, ApiType, Config, DisplayOptions, PromptContext},
    ocr,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy)]
pub struct Target {
    window: isize,
    pid: u32,
    screen: RECT,
    client: POINT,
}
fn origin(h: HWND) -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { ClientToScreen(h, &mut point).as_bool().then_some(point) }
}
fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    pid
}
fn shift(mut rect: RECT, x: i32, y: i32) -> RECT {
    rect.left += x;
    rect.right += x;
    rect.top += y;
    rect.bottom += y;
    rect
}
fn contains(a: RECT, b: RECT) -> bool {
    a.left <= b.left
        && a.top <= b.top
        && a.right >= b.right
        && a.bottom >= b.bottom
        && b.left < b.right
        && b.top < b.bottom
}
impl Target {
    pub fn new(window: isize, screen: RECT, cfg: &Config) -> Option<Self> {
        let h = HWND(window as _);
        let pid = owner(h);
        if pid == 0
            || pid == std::process::id()
            || crate::util::get_app_context(h)
                .0
                .is_some_and(|e| cfg.is_disabled_app(&e))
        {
            return None;
        }
        Some(Self {
            window,
            pid,
            screen,
            client: origin(h)?,
        })
    }
    pub fn allowed(&self, cfg: &Config) -> bool {
        self.valid()
            && !crate::util::get_app_context(HWND(self.window as _))
                .0
                .is_some_and(|e| cfg.is_disabled_app(&e))
    }
    pub fn valid(&self) -> bool {
        owner(HWND(self.window as _)) == self.pid
    }
    fn bounds(&self, follow: bool) -> Option<(RECT, RECT)> {
        let h = HWND(self.window as _);
        if unsafe { IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() } {
            return None;
        }
        let frame = capture::window_frame_rect(h);
        let pt = origin(h)?;
        let rect = if follow {
            shift(self.screen, pt.x - self.client.x, pt.y - self.client.y)
        } else {
            self.screen
        };
        contains(frame, rect).then_some((frame, rect))
    }
}

#[derive(Default)]
struct Stable {
    candidate: Option<String>,
    last: String,
}
impl Stable {
    fn accept(&mut self, text: &str) -> bool {
        let key = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.candidate.as_ref() != Some(&key) {
            self.candidate = Some(key);
            return false;
        }
        if self.last == key {
            return false;
        }
        self.last = key;
        true
    }
}

pub enum Event {
    Source(String, String),
    Result(String, String),
    Explanation(String, String),
    Status(&'static str),
    Closed,
}
struct Shared {
    revision: AtomicU64,
    events: Mutex<Vec<(u64, Event)>>,
    display: Mutex<DisplayOptions>,
    main: isize,
}
impl Shared {
    fn current(&self, id: u64) -> bool {
        self.revision.load(Ordering::Acquire) == id
    }
    fn next(&self) -> u64 {
        self.revision
            .try_update(Ordering::AcqRel, Ordering::Acquire, |v| {
                (v != 0).then_some(v + 1)
            })
            .map_or(0, |v| v + 1)
    }
    fn send(&self, id: u64, event: Event) {
        if id == 0 || !self.current(id) {
            return;
        }
        self.events.lock().unwrap().push((id, event));
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.main as _)),
                NOTIFY,
                Default::default(),
                Default::default(),
            );
        }
    }
}
pub const NOTIFY: u32 = WM_APP + 81;
pub struct Session {
    shared: Arc<Shared>,
    worker: Option<thread::Thread>,
    inference: Option<thread::Thread>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.shared.revision.store(0, Ordering::Release);
        if let Some(t) = &self.inference {
            t.unpark();
        }
        if let Some(t) = &self.worker {
            t.unpark();
        }
    }
}
impl Session {
    fn new(main: HWND) -> Self {
        Self {
            shared: Arc::new(Shared {
                revision: AtomicU64::new(1),
                events: Mutex::default(),
                display: Mutex::default(),
                main: main.0 as isize,
            }),
            worker: None,
            inference: None,
        }
    }
    pub fn configure(&self, display: DisplayOptions) {
        *self.shared.display.lock().unwrap() = display;
        if let Some(worker) = &self.worker {
            worker.unpark();
        }
    }
    pub fn take(&self) -> Vec<Event> {
        let events = std::mem::take(&mut *self.shared.events.lock().unwrap());
        events
            .into_iter()
            .filter_map(|(id, event)| self.shared.current(id).then_some(event))
            .collect()
    }
}

fn loopback(url: &str) -> bool {
    let Some((host, _)) = url.strip_prefix("http://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    let Some((ip, port)) = host.rsplit_once(':') else {
        return false;
    };
    matches!(ip, "127.0.0.1" | "localhost" | "[::1]") && port.parse::<u16>().is_ok_and(|p| p > 0)
}
pub fn profile(cfg: &Config) -> Option<&ApiProfile> {
    cfg.api_profiles.iter().find(|p| {
        p.name == cfg.default_api_profile
            && matches!(
                p.api_type,
                ApiType::LlamaCpp | ApiType::Ollama | ApiType::LmStudio | ApiType::OpenAI
            )
            && loopback(&p.api_url)
            && !p.model_name.trim().is_empty()
    })
}
pub fn explainer(cfg: &Config) -> Option<&ApiProfile> {
    // 翻訳専用モデルは指示文も翻訳してしまうため自動解説には使わない。
    profile(cfg).filter(|p| {
        let name = p.model_name.to_ascii_lowercase();
        !(name.contains("plamo") && name.contains("translate"))
            && !p.explain_prompt.trim().is_empty()
    })
}
// 自動処理では認証情報、プロキシ、転送先やクラウドAPIを使わない。
fn ask(p: &ApiProfile, prompt: &str) -> Option<String> {
    if !loopback(&p.api_url) {
        return None;
    }
    let url = p
        .api_url
        .replacen("http://localhost:", "http://127.0.0.1:", 1);
    let agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .new_agent();
    let mut body = serde_json::json!({
        "model": p.model_name, "messages": [{"role":"user","content":prompt}],
        "stream":false
    });
    if p.max_tokens > 0 {
        body["max_tokens"] = p.max_tokens.into();
    }
    let v: serde_json::Value = agent
        .post(&url)
        .send_json(body)
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    let s = v["choices"][0]["message"]["content"].as_str()?.trim();
    (!s.is_empty()).then(|| s.to_owned())
}
fn explain(cfg: &Config, source: &str, tr: &str) -> (String, String) {
    let Some(p) = explainer(cfg) else {
        return ("ローカル解説モデル未設定".into(), String::new());
    };
    let ctx = PromptContext {
        original_text: source.into(),
        translated_text: tr.into(),
        ..Default::default()
    };
    let prompt = format!(
        "{}\n短い一文だけで説明してください。",
        cfg.fill_prompt(&p.explain_prompt, &ctx)
    );
    (
        ask(p, &prompt).unwrap_or_else(|| "ローカル解説を取得できませんでした".into()),
        p.name.clone(),
    )
}
static INFERENCE: Mutex<()> = Mutex::new(());
pub fn automatic(main: HWND, cfg: Config, source: String, tr: String) -> Session {
    let session = Session::new(main);
    let state = session.shared.clone();
    thread::spawn(move || {
        let _lock = INFERENCE.lock().unwrap();
        if state.current(1) {
            let (s, name) = explain(&cfg, &source, &tr);
            state.send(1, Event::Explanation(s, name));
        }
    });
    session
}
fn translate(cfg: &Config, s: &str) -> Option<(String, String)> {
    if cfg.default_translator == "llm"
        && let Some(p) = profile(cfg)
    {
        let ctx = PromptContext {
            original_text: s.into(),
            ..Default::default()
        };
        return ask(p, &cfg.fill_prompt(&p.translate_prompt, &ctx)).map(|t| (t, "llm".into()));
    }
    if !matches!(
        (cfg.source_lang.as_str(), cfg.target_lang.as_str()),
        ("en", "ja") | ("ja", "en")
    ) {
        return None;
    }
    crate::onnx_translate::translate(s, cfg.target_lang == "ja")
        .ok()
        .map(|t| (t, "local".into()))
}

#[derive(Default)]
struct Reader {
    client: Option<windows::Win32::UI::Accessibility::IUIAutomation>,
    cached: Option<(String, String, String)>,
}
impl Reader {
    fn read(&mut self, t: Target, cfg: &Config, follow: bool) -> Option<(String, String)> {
        let (frame, r) = t.bounds(follow)?;
        let h = HWND(t.window as _);
        let pt = POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        };
        if unsafe { GetAncestor(WindowFromPoint(pt), GA_ROOT) } == h
            && let Some(text) = crate::uia::region_text(&mut self.client, pt, r, t.pid)
        {
            if t.bounds(follow) != Some((frame, r))
                || unsafe { GetAncestor(WindowFromPoint(pt), GA_ROOT) } != h
            {
                return None;
            }
            return Some((text, "UIA".into()));
        }
        let full = capture::capture_window(h).ok()?;
        if !t.valid() || t.bounds(follow) != Some((frame, r)) {
            return None;
        }
        let sx = full.width as f32 / (frame.right - frame.left) as f32;
        let sy = full.height as f32 / (frame.bottom - frame.top) as f32;
        let img = capture::crop(
            &full,
            ((r.left - frame.left) as f32 * sx) as i32,
            ((r.top - frame.top) as f32 * sy) as i32,
            ((r.right - r.left) as f32 * sx) as i32,
            ((r.bottom - r.top) as f32 * sy) as i32,
        )?;
        let hash = capture::hash_hex(&img);
        if let Some((prev, s, engine)) = &self.cached
            && *prev == hash
        {
            return Some((s.clone(), engine.clone()));
        }
        let preferred = match cfg.default_ocr.as_str() {
            "oneocr" => "oneocr",
            "paddle" => "paddle",
            _ => "win",
        };
        let run = |e| {
            ocr::run(
                e,
                cfg,
                &img,
                ocr::Focus::All,
                &PromptContext::default(),
                false,
            )
            .map(|v| (v.text, e.to_string()))
        };
        let (s, engine) = run(preferred)
            .or_else(|e| {
                if preferred != "win" {
                    run("win")
                } else {
                    Err(e)
                }
            })
            .or_else(|err| {
                if err.contains("テキストを検出できません") {
                    Ok((String::new(), "win".to_string()))
                } else {
                    Err(err)
                }
            })
            .ok()?;
        self.cached = Some((hash, s.clone(), engine.clone()));
        Some((s, engine))
    }
}

static READ: Mutex<()> = Mutex::new(());
pub fn monitor(main: HWND, target: Target, cfg: Config, prior: String) -> Session {
    let mut session = Session::new(main);
    session.configure(cfg.display);
    let state = session.shared.clone();
    let cfg = Arc::new(cfg);
    let pending = Arc::new(Mutex::new(None::<(u64, String)>));
    let inference = {
        let (state, cfg, pending) = (state.clone(), cfg.clone(), pending.clone());
        thread::spawn(move || {
            loop {
                thread::park();
                if state.current(0) {
                    break;
                }
                let job = pending.lock().unwrap().take();
                let Some((id, s)) = job else { continue };
                let _lock = INFERENCE.lock().unwrap();
                if !state.current(id) {
                    continue;
                }
                let start = std::time::Instant::now();
                let visible = state.display.lock().unwrap().translation;
                let (tr, engine) = if visible {
                    translate(&cfg, &s).unwrap_or_default()
                } else {
                    Default::default()
                };
                crate::util::perf_log(
                    cfg.perf_log,
                    &format!(
                        "continuous-translate {engine} {}ms",
                        start.elapsed().as_millis()
                    ),
                );
                if visible {
                    state.send(id, Event::Result(tr.clone(), engine));
                }
                let display = *state.display.lock().unwrap();
                if display.auto && display.explanation && state.current(id) {
                    let (text, name) = explain(&cfg, &s, &tr);
                    state.send(id, Event::Explanation(text, name));
                }
            }
        })
    };
    session.inference = Some(inference.thread().clone());
    session.worker = Some(
        thread::spawn(move || {
            crate::worker::init_com();
            let mut reader = Reader::default();
            let mut stable = Stable {
                last: prior.split_whitespace().collect::<Vec<_>>().join(" "),
                ..Default::default()
            };
            let mut paused = false;
            while !state.current(0) {
                let started = std::time::Instant::now();
                if !target.valid() {
                    state.send(state.next(), Event::Closed);
                    break;
                }
                let display = *state.display.lock().unwrap();
                let read = {
                    let _guard = READ.lock().unwrap();
                    if state.current(0) {
                        break;
                    }
                    reader.read(target, &cfg, display.follow)
                };
                if state.current(0) {
                    break;
                }
                if !target.valid() {
                    state.send(state.next(), Event::Closed);
                    break;
                }
                if display.follow != state.display.lock().unwrap().follow {
                    stable.candidate = None;
                    continue;
                }
                match read {
                    Some((s, via)) => {
                        if paused {
                            state.send(
                                state.revision.load(Ordering::Acquire),
                                Event::Status("継続中"),
                            );
                            paused = false;
                        }
                        if stable.accept(&s) {
                            crate::util::perf_log(
                                cfg.perf_log,
                                &format!(
                                    "continuous-read {via} {}ms",
                                    started.elapsed().as_millis()
                                ),
                            );
                            let id = state.next();
                            if id == 0 {
                                break;
                            }
                            state.send(id, Event::Source(s.clone(), via));
                            if !s.trim().is_empty()
                                && (display.translation || display.auto && display.explanation)
                            {
                                *pending.lock().unwrap() = Some((id, s));
                                inference.thread().unpark();
                            }
                        }
                    }
                    None if !paused => {
                        paused = true;
                        stable.candidate = None;
                        state.send(
                            state.revision.load(Ordering::Acquire),
                            Event::Status("取得休止中"),
                        );
                    }
                    _ => {}
                }
                thread::park_timeout(
                    Duration::from_millis(display.interval).saturating_sub(started.elapsed()),
                );
            }
            inference.thread().unpark();
            drop(reader);
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        })
        .thread()
        .clone(),
    );
    session
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_text() {
        let mut s = Stable::default();
        assert!(!s.accept(" A"));
        assert!(s.accept("A "));
        assert!(!s.accept("A"));
        assert!(!s.accept("B"));
        assert!(!s.accept("C"));
        assert!(s.accept("C"));
    }
    #[test]
    fn latest_only() {
        let s = Session::new(HWND::default());
        let shared = s.shared.clone();
        shared.events.lock().unwrap().push((1, Event::Closed));
        assert_eq!(shared.next(), 2);
        assert!(s.take().is_empty());
        drop(s);
        assert_eq!(shared.next(), 0);
    }
    #[test]
    fn local_only() {
        assert!(loopback("http://127.0.0.1:8080/v1/chat/completions"));
        for s in [
            "http://localhost:80@external:80/",
            "http://localhost.example:80/",
            "https://example.com/",
            "http://127.0.0.1:80@remote/",
        ] {
            assert!(!loopback(s))
        }
    }
    #[test]
    fn translation_only_profile_cannot_explain() {
        let mut cfg = Config {
            default_api_profile: "local".into(),
            api_profiles: vec![ApiProfile {
                name: "local".into(),
                api_type: ApiType::LlamaCpp,
                model_name: "plamo-3-translate-2b".into(),
                api_url: "http://localhost:8080/v1/chat/completions".into(),
                explain_prompt: "{{original_text}}".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(profile(&cfg).is_some());
        assert!(explainer(&cfg).is_none());
        cfg.api_profiles[0].model_name = "chat".into();
        assert!(explainer(&cfg).is_some());
        cfg.api_profiles[0].api_url = "https://example.invalid/".into();
        assert!(explainer(&cfg).is_none() && profile(&cfg).is_none());
    }
    #[test]
    fn old_config_and_display() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(cfg.display.follow && !cfg.display.auto);
        for bits in 0..8 {
            let mut d = cfg.display;
            d.source = bits & 1 != 0;
            d.translation = bits & 2 != 0;
            d.explanation = bits & 4 != 0;
            d.normalize();
            assert!(d.translation || d.explanation || d.source);
            assert_eq!(d.translation, bits == 0 || bits & 2 != 0);
        }
    }
}
