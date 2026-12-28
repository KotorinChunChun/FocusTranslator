//! メインスレッドでの監視開始、取消、表示更新。
use super::*;
use crate::live::{self, Event, Session, Target};
// 次の字幕を処理中に停止したときだけ、直前の完了分を原文と一緒に戻す。
struct Completed {
    source: String,
    via_uia: bool,
    ocr: String,
    results: results::Results,
    explanation: Option<String>,
    profile: String,
}
#[derive(Default)]
pub struct Control {
    pub target: Option<Target>,
    pub monitor: Option<Session>,
    pub(super) auto: Option<(u64, Session)>,
    pub retained: bool,
    completed: Option<Completed>,
}
pub fn active() -> bool {
    with_app(|a| a.live.monitor.is_some()).unwrap_or(false)
}
pub fn start_continuous(a: &mut App) {
    if a.live.monitor.is_some() {
        return;
    }
    let Some(t) = a.live.target.filter(|t| t.allowed(&a.cfg)) else {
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
    let prior =
        if a.results.text().is_some_and(|s| !s.trim().is_empty()) || !a.cfg.display.translation {
            a.source.clone()
        } else {
            String::new()
        };
    let explain_prior = !prior.is_empty() && a.explanation.is_none();
    a.live.monitor = Some(live::monitor(a.main, t, a.cfg.clone(), prior));
    if explain_prior {
        auto(a);
    }
    sync_overlay(a);
}
pub fn stop(a: &mut App) {
    if a.live.monitor.take().is_none() {
        return;
    }
    if a.tr_pending
        && let Some(last) = a.live.completed.take()
    {
        a.source = last.source;
        a.via_uia = last.via_uia;
        a.cur_ocr = last.ocr;
        a.results = last.results;
        a.explanation = last.explanation;
        a.explain_profile = last.profile;
        a.scroll_y = 0;
    }
    a.live.completed = None;
    a.tr_pending = false;
    a.explaining = false;
    a.live.auto = None;
    a.status = Some("停止しました".into());
    sync_overlay(a);
}
pub fn auto(a: &mut App) {
    a.live.auto = None;
    let d = a.cfg.display;
    if (a.live.retained && a.live.monitor.is_none())
        || !d.auto
        || !d.explanation
        || a.explanation.is_some()
        || a.source.is_empty()
        || a.explaining
        || a.tr_pending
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
                a.live.target = None;
                stop(a);
                a.status = Some("対象が閉じられました".into());
            }
            Event::Status(msg) => a.status = Some(msg.into()),
            Event::Source(s, via) => {
                a.live.auto = None;
                if a.results.text().is_some_and(|s| !s.trim().is_empty()) {
                    a.live.completed = Some(Completed {
                        source: std::mem::take(&mut a.source),
                        via_uia: a.via_uia,
                        ocr: std::mem::take(&mut a.cur_ocr),
                        results: std::mem::take(&mut a.results),
                        explanation: a.explanation.take(),
                        profile: std::mem::take(&mut a.explain_profile),
                    });
                }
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
                    a.live.completed = None;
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
                if !a.cfg.display.auto || !a.cfg.display.explanation {
                    continue;
                }
                a.explanation = Some(s);
                a.explain_profile = name;
            }
        }
    }
    sync_overlay(a);
}

// メニューのメッセージループ中はAppの借用を保持しない。
pub fn display_menu() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Some((hwnd, d, running, local, all, retained)) = with_app(|a| {
        (
            a.main,
            a.cfg.display,
            a.live.monitor.is_some(),
            live::explainer(&a.cfg).is_some(),
            a.cfg.result_view.all,
            a.live.retained,
        )
    }) else {
        return;
    };
    let id = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |id, label: &str, on, enabled: bool| {
            let mut flags = MF_STRING;
            if on {
                flags |= MF_CHECKED
            }
            if !enabled {
                flags |= MF_GRAYED
            }
            let text = util::to_wide(label);
            let _ = AppendMenuW(menu, flags, id, PCWSTR(text.as_ptr()));
        };
        let multiple = [d.source, d.translation, d.explanation]
            .into_iter()
            .filter(|v| *v)
            .count()
            > 1;
        add(1, "原文", d.source, !d.source || multiple);
        add(2, "訳文", d.translation, !d.translation || multiple);
        add(3, "解説", d.explanation, !d.explanation || multiple);
        add(
            4,
            if local {
                "自動解説（ローカル）"
            } else {
                "自動解説（ローカルモデル未設定）"
            },
            d.auto,
            local || d.auto,
        );
        if !retained {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add(7, "すべての候補を表示", all, true);
        }
        if running {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            for n in [100, 200, 500, 1000] {
                add(
                    n,
                    &format!("確認間隔  {n} ms"),
                    n as u64 == d.interval,
                    true,
                );
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add(5, "ウィンドウ追従", d.follow, true);
            add(6, "画面座標に固定", !d.follow, true);
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        choice.0
    };
    if id == 7 {
        change_view(|v| v.all = !v.all);
        return;
    }
    if id == 0 {
        return;
    }
    with_app(|a| {
        if a.mode == Mode::Idle {
            return;
        }
        let mut opts = d;
        match id {
            1 => opts.source = !opts.source,
            2 => opts.translation = !opts.translation,
            3 => opts.explanation = !opts.explanation,
            4 => {
                opts.auto = !opts.auto;
                if opts.auto {
                    opts.explanation = true;
                }
            }
            5 | 6 => opts.follow = id == 5,
            100 | 200 | 500 | 1000 => opts.interval = id as u64,
            _ => return,
        }
        let mut saved = Config::load();
        saved.display = opts;
        if saved.try_save().is_err() {
            a.status = Some("表示設定を保存できませんでした".into());
            sync_overlay(a);
            return;
        }
        a.cfg.display = opts;
        a.scroll_y = 0;
        if let Some(session) = &a.live.monitor {
            if opts.translation
                && !d.translation
                && a.results.text().is_none()
                && !a.source.is_empty()
            {
                // 原文だけの間は翻訳していないので、表示を戻す時点の領域を再確認。
                a.live.monitor = None;
                start_continuous(a);
                return;
            }
            session.configure(opts);
            if !opts.translation {
                a.tr_pending = false;
            }
        }
        if !opts.auto || !opts.explanation {
            a.live.auto = None;
        } else if !d.auto || !d.explanation {
            auto(a);
        }
        sync_overlay(a);
    });
}
