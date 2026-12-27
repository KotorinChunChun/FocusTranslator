//! メインスレッドでの監視開始、取消、表示更新。
use super::*;
use crate::live::{self, Event, Session, Target};
#[derive(Default)]
pub struct Control {
    pub target: Option<Target>,
    pub monitor: Option<Session>,
    auto: Option<(u64, Session)>,
    pub retained: bool,
}
pub fn active() -> bool {
    with_app(|a| a.live.monitor.is_some()).unwrap_or(false)
}
pub fn start_continuous(a: &mut App) {
    if a.live.monitor.is_some() {
        return;
    }
    let Some(t) = a.live.target.filter(|t| t.valid()) else {
        a.live.target = None;
        a.status = Some("対象を再選択してください".into());
        sync_overlay(a);
        return;
    };
    a.generation += 1;
    a.live.auto = None;
    a.error_only = false;
    a.mode = Mode::Pinned;
    a.busy = false;
    a.ocr_pending = false;
    a.tr_pending = false;
    a.explaining = false;
    a.status = Some("継続中".into());
    a.badge = None;
    a.copy_notice = None;
    a.capture_id = None;
    a.recog_id = None;
    a.last_img = None;
    a.last_full_img = None;
    a.last_crop_rect = None;
    a.uia_nodes.clear();
    a.uia_json.clear();
    a.uia_path.clear();
    a.selected_text = None;
    a.app_title.clear();
    a.app_exe.clear();
    a.via_clipboard = false;
    a.live.retained = true;
    let prior = if a.results.text().is_some() {
        a.source.clone()
    } else {
        String::new()
    };
    a.live.monitor = Some(live::monitor(a.main, t, a.cfg.clone(), prior));
    sync_overlay(a);
}
pub fn stop(a: &mut App) {
    if a.live.monitor.take().is_none() {
        return;
    }
    a.tr_pending = false;
    a.explaining = false;
    a.status = Some("停止しました".into());
    sync_overlay(a);
}
pub fn auto(a: &mut App) {
    a.live.auto = None;
    let d = a.cfg.display;
    if !d.auto
        || !d.explanation
        || a.explanation.is_some()
        || a.source.is_empty()
        || a.explaining
        || a.live.monitor.is_some()
    {
        return;
    }
    a.live.auto = Some((
        a.generation,
        live::automatic(
            a.main,
            a.cfg.clone(),
            a.source.clone(),
            a.results.text().unwrap_or_default().into(),
        ),
    ));
}
pub fn receive(a: &mut App) {
    let mut events = a
        .live
        .monitor
        .as_ref()
        .map(Session::take)
        .unwrap_or_default();
    if let Some((generation, session)) = &a.live.auto {
        let extra = session.take();
        if *generation == a.generation && !a.explaining && a.explanation.is_none() {
            events.extend(extra)
        }
    }
    if events.is_empty() {
        return;
    }
    for event in events {
        match event {
            Event::Closed => {
                a.live.monitor = None;
                a.live.target = None;
                a.tr_pending = false;
                a.status = Some("対象が閉じられました".into());
            }
            Event::Status(msg) => a.status = Some(msg.into()),
            Event::Source(s, via) => {
                a.source = s;
                a.via_uia = via == "UIA";
                a.cur_ocr = via;
                a.explanation = None;
                a.explain_profile.clear();
                a.results.clear();
                a.scroll_y = 0;
                a.tr_pending = a.cfg.display.translation && !a.source.trim().is_empty();
                a.status = Some(
                    if a.source.trim().is_empty() {
                        "文字待ち"
                    } else {
                        "継続中"
                    }
                    .into(),
                );
            }
            Event::Result(text, engine) => {
                a.tr_pending = false;
                if text.is_empty() {
                    a.status = Some("ローカル翻訳を利用できません".into());
                } else {
                    let profile = (engine == "llm").then(|| a.cfg.default_api_profile.clone());
                    a.results.accept(results::Translation {
                        text,
                        engine,
                        detail: profile.clone(),
                        profile,
                        source_lang: a.cfg.source_lang.clone(),
                        target_lang: a.cfg.target_lang.clone(),
                        ..Default::default()
                    });
                }
            }
            Event::Explanation(s, name) => {
                a.explanation = Some(s);
                a.explain_profile = name;
            }
        }
    }
    sync_overlay(a);
}
