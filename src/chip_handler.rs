// チップ操作ハンドラ (SPEC v0.3 §8)
// オーバーレイのチップボタン押下時の処理をまとめたモジュール。
// app_state.rs から分離して可読性を向上させる。
use crate::app_state::{self, Mode, main_hwnd, sync_overlay, with_app};
use crate::config::Config;
use crate::engine;
use crate::overlay;
use crate::util;

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
use windows::core::{PCWSTR, w};

/// handle_chip 冒頭でAppから取り出す状態一式。
/// App の借用を解放してからダイアログ表示やワーカー起動を行うためのスナップショット。
struct ChipCtx {
    cfg: Config,
    source: String,
    last_img: Option<std::sync::Arc<crate::capture::Captured>>,
    last_focus: crate::ocr::Focus,
    /// 対象アプリ全体のキャプチャ画像とその内での last_img の位置 (SPECv0.5.2追補)
    last_full_img: Option<std::sync::Arc<crate::capture::Captured>>,
    last_crop_rect: Option<RECT>,
    origin: POINT,
    target: isize,
    main: isize,
    anchor: (i32, i32),
    cur_tr: String,
    recog_id: Option<i64>,
    capture_id: Option<i64>,
    held_ctx: crate::worker::AppContext,
}

const HELP_DETAILS: &str = "抽出：普通だと難しい箇所にあるテキストも正確に抽出できます。\n・カーソル下のUIにあるテキストの抽出\n・コピーしているテキストの抽出\n・画面に表示しきれていないテキストを抽出\n・部分選択したテキストの抽出\n・スクリーンショットからのテキストの抽出\n\n翻訳：英文を無料で即座に翻訳できます。\n・標準エンジンで高速翻訳\n・LLMで高精度翻訳\n\n解説：AIに解説を求めることができます。\n・プロンプトテンプレート編集\n・モデル変更\n・タイトルや構成情報の追加\n・スクリーンショット添付";

fn help_dialog_text(boss_guard: bool) -> (String, String) {
    let title = if boss_guard {
        "使い方"
    } else {
        "FocusTranslatorの使い方"
    };
    (title.to_string(), format!("{title}\n\n{HELP_DETAILS}"))
}

/// 現在のアプリ状態からプロンプト置換用コンテキストを組み立てる (SPECv0.4 §7.1)。
/// translated_text / tr_engine は最新の翻訳結果があるときのみ値を持つ。
fn prompt_ctx_from_app(original: &str) -> crate::config::PromptContext {
    with_app(|app| crate::config::PromptContext {
        original_text: original.to_string(),
        translated_text: app.results.text().unwrap_or_default().into(),
        app_title: app.app_title.clone(),
        app_exe: app.app_exe.clone(),
        uia_path: app.uia_path.clone(),
        uia_detail: app.uia_json.clone(),
        ocr_engine: if app.via_uia {
            String::new()
        } else {
            app.cur_ocr.clone()
        },
        tr_engine: app.results.engine().into(),
    })
    .unwrap_or_default()
}

/// 現在保持している対象アプリ全体画像と対象矩形をLLM添付用にまとめる。
fn current_prompt_image() -> Option<crate::worker::PromptImage> {
    with_app(|app| crate::worker::PromptImage::new(app.last_full_img.clone(), app.last_crop_rect))
        .flatten()
}

/// テキストを原文として採用し再翻訳する共通処理。UIAパスノードチップと「選択中の文字列」
/// チップのどちらも、OCRを介さずテキストをそのまま採用する点で同じ形になるため共用する。
fn adopt_text_and_retranslate(text: String, cur_tr: String, recog_id: Option<i64>, main: isize) {
    let new_gen = with_app(|app| {
        app.live = Default::default();
        app.generation += 1;
        app.mode = Mode::Pinned;
        app.source = text.clone();
        app.results.clear();
        app.via_uia = true;
        // 翻訳ブロックを消さず「翻訳中」を出すためのフラグ (SPECv0.5.4 §6)
        app.tr_pending = true;
        let engine_name = engine::tr_display_name(&app.cur_tr, &app.cfg);
        app.status = Some(format!("{} で翻訳中…", engine_name));
        app.busy = true;
        sync_overlay(app);
        app.generation
    })
    .unwrap_or(0);
    let cfg2 = Config::load();
    let pc = prompt_ctx_from_app(&text);
    crate::worker::retranslate(
        new_gen,
        cur_tr,
        cfg2,
        text,
        main,
        recog_id,
        pc,
        current_prompt_image(),
    );
}

/// 直前のキャプチャで得た環境情報を破棄して、新しい入力セッションを開始する
/// (SPECv0.5.4 §20: クリップボード取り込みは右Ctrl取得分を引き継がない)。
/// 戻り値は新しい世代番号と、翻訳エンジン・メインHWND・アンカー位置。
fn begin_fresh_session(status: &str) -> Option<(u64, String, isize, (i32, i32))> {
    with_app(|app| {
        app.live = Default::default();
        app.generation += 1;
        app.mode = Mode::Pinned;
        // 対象アプリ・UIA・選択・保持画像・ログIDをすべて破棄する
        app.source.clear();
        app.results.clear();
        app.badge = None;
        app.error_only = false;
        app.app_title = String::new();
        app.app_exe = String::new();
        app.uia_path = String::new();
        app.uia_json = String::new();
        app.uia_nodes = Vec::new();
        app.control_type = None;
        app.selected_text = None;
        app.last_img = None;
        app.last_focus = crate::ocr::Focus::All;
        app.last_full_img = None;
        app.last_crop_rect = None;
        app.capture_id = None;
        app.recog_id = None;
        app.explanation = None;
        app.explain_profile = String::new();
        app.explaining = false;
        app.via_uia = false;
        app.via_clipboard = false;
        app.scroll_y = 0;
        // 取り込み中は両ブロックを処理中表示にする (SPECv0.5.4 §6)
        app.ocr_pending = true;
        app.tr_pending = true;
        app.status = Some(status.to_string());
        app.busy = true;
        sync_overlay(app);
        (
            app.generation,
            app.cur_tr.clone(),
            app.main.0 as isize,
            app.anchor,
        )
    })
}

/// 「コピー中の内容」チップ (SPECv0.5.4 §20): クリップボードのテキスト/画像を
/// 新規セッションとして取り込む。テキストはそのまま原文として、画像はOCRへ回して翻訳する。
fn chip_clipboard(c: ChipCtx) {
    match crate::util::clipboard_kind() {
        crate::util::ClipboardKind::Text => {
            let text =
                crate::util::get_clipboard_text(main_hwnd()).filter(|t| !t.trim().is_empty());
            let Some(text) = text else {
                with_app(|app| {
                    app.badge = Some("クリップボードのテキストを取得できませんでした".into());
                    sync_overlay(app);
                });
                return;
            };
            let Some((new_gen, cur_tr, main, anchor)) =
                begin_fresh_session("コピー中のテキストを翻訳中…")
            else {
                return;
            };
            // 取り込んだテキストを即座に原文として見せる (OCRは不要なので pending も解除)
            with_app(|app| {
                app.source = text.clone();
                app.via_clipboard = true;
                app.ocr_pending = false;
                sync_overlay(app);
            });
            crate::worker::clipboard_text(new_gen, Config::load(), text, cur_tr, main, anchor);
        }
        crate::util::ClipboardKind::Image => {
            let Some(img) = crate::util::get_clipboard_image(main_hwnd()) else {
                with_app(|app| {
                    app.badge = Some("クリップボードの画像を取得できませんでした".into());
                    sync_overlay(app);
                });
                return;
            };
            let Some((new_gen, cur_tr, main, anchor)) =
                begin_fresh_session("コピー中の画像を認識中…")
            else {
                return;
            };
            let img = std::sync::Arc::new(img);
            with_app(|app| {
                app.last_img = Some(img.clone());
                sync_overlay(app);
            });
            // 保持画像を新規capture (mode=clipboard) としてOCR→翻訳する
            crate::worker::reocr(crate::worker::ReocrJob {
                generation: new_gen,
                capture_id: None,
                img: Some(img),
                focus: crate::ocr::Focus::All,
                x: 0,
                y: 0,
                target: 0,
                ocr_engine: c.cfg.default_ocr.clone(),
                tr_engine: cur_tr,
                cfg: Config::load(),
                main,
                anchor,
                ctx: crate::worker::AppContext {
                    exe: None,
                    title: String::new(),
                    uia_path: String::new(),
                    uia_nodes: Vec::new(),
                    uia_json: String::new(),
                    control_type: None,
                    selected_text: None,
                },
                force_pin: true,
                perf_label: "clipboard_image",
                held_full_img: None,
                held_crop_rect: None,
                fresh_capture: true,
                log_mode: "clipboard",
            });
        }
        crate::util::ClipboardKind::None => {}
    }
}

/// 画像編集モードの「編集終了」確定処理: 編集セッション中に確定した最終画像を
/// App/DBへ反映し、同一capture配下で再認識する (SPECv0.4 §4-3, §8.2.1)。
/// 「選択範囲を残す/消す」「元に戻す」は編集セッション内(overlay.rs)で完結し、
/// OCR/翻訳の再実行はここ(編集終了時)でのみ行う。
/// final_rect: 全体画像内での最終画像の位置 (SPECv0.5.2追補。全体画像が無いセッションは None)。
fn commit_edited_image(
    new_img: std::sync::Arc<crate::capture::Captured>,
    final_rect: Option<RECT>,
) {
    let Some((cap_id, ocr_engine, cur_tr2, cfg2, main2, anchor2, held_ctx, full_img)) =
        with_app(|app| {
            app.last_img = Some(new_img.clone());
            app.last_crop_rect = final_rect;
            app.live = Default::default();
            app.generation += 1;
            app.mode = Mode::Pinned;
            // 再認識→再翻訳のため両ブロックを処理中表示にする (SPECv0.5.4 §6)
            app.ocr_pending = true;
            app.tr_pending = true;
            app.results.clear();
            app.status = Some("再認識中…".into());
            app.busy = true;
            sync_overlay(app);
            (
                app.capture_id,
                app.cur_ocr.clone(),
                app.cur_tr.clone(),
                app.cfg.clone(),
                app.main.0 as isize,
                app.anchor,
                app.held_ctx(),
                app.last_full_img.clone(),
            )
        })
    else {
        return;
    };
    if cfg2.log_enabled
        && cfg2.debug_mode
        && let Some(cid) = cap_id
    {
        let rect_tuple = final_rect.map(|r| (r.left, r.top, r.right - r.left, r.bottom - r.top));
        crate::logdb::replace_capture_image(cid, &new_img, rect_tuple);
    }
    let new_gen = with_app(|app| app.generation).unwrap_or(0);
    // クロップ済みの新しい画像が対象のため、行/段落の絞り込みは行わず全体をOCRする
    crate::worker::reocr(crate::worker::ReocrJob {
        generation: new_gen,
        capture_id: cap_id,
        img: Some(new_img),
        focus: crate::ocr::Focus::All,
        x: 0,
        y: 0,
        target: 0,
        ocr_engine,
        tr_engine: cur_tr2,
        cfg: cfg2,
        main: main2,
        anchor: anchor2,
        ctx: held_ctx,
        force_pin: true,
        perf_label: "reocr_edited",
        held_full_img: full_img,
        held_crop_rect: final_rect,
        fresh_capture: false,
        log_mode: "chip",
    });
}

/// 画像編集のUndo履歴を1段階巻き戻す(編集セッション内で完結、OCRは再実行しない)。
/// 「元に戻す」チップと Ctrl+Z ポーリング(app_state::tick)の両方から呼ばれる共通処理。
pub fn perform_edit_undo() {
    if overlay::undo_edit() {
        with_app(sync_overlay);
    }
}

/// 編集アクション (選択範囲を残す/消す) を実行してオーバーレイを再描画する。
/// いずれも編集モードは終了せず作業中画像だけを差し替える (OCR/翻訳の再実行は編集終了時のみ)。
/// 失敗時はエラー内容をバッジ表示する。
fn run_edit_action(action: impl FnOnce() -> Result<(), String>) {
    let badge = action().err();
    with_app(|app| {
        if let Some(msg) = badge {
            app.badge = Some(msg);
        }
        sync_overlay(app);
    });
}

/// 画像編集モード中に禁止するチップか (OCR/翻訳エンジン切替・解説・言語反転・
/// UIAノード・テキスト編集)。編集セッションと再認識の衝突によるUI操作不能を防ぐ。
/// overlay_layout 側の無効表示と対で、ハンドラ側でも二重にガードする。
fn forbidden_while_editing(id: usize) -> bool {
    // id < CHIP_COPY はOCRチップ(CHIP_OCR_BASE..)と翻訳チップ(CHIP_TR_BASE..)の全域
    id < overlay::CHIP_COPY
        || (overlay::CHIP_EXPLAIN_BASE..overlay::CHIP_UIA_NODE_BASE).contains(&id)
        || matches!(
            id,
            overlay::CHIP_EXPLAIN
                | overlay::CHIP_SWAP_LANG
                | overlay::CHIP_EDIT_SRC
                | overlay::CHIP_EDIT_TR
                | overlay::CHIP_TOGGLE_TR
                | overlay::CHIP_EDIT_EXP
                | overlay::CHIP_SELECTED_TEXT
        )
        || id >= overlay::CHIP_UIA_NODE_BASE
}

/// チップ押下 (SPEC §8): 押下時点でピン留めし、再OCR/再翻訳を実行
pub fn handle_chip(id: usize) {
    // 画像編集中はエンジン切替等を受け付けない (SPECv0.4.9追補)
    if overlay::is_editing_image() && forbidden_while_editing(id) {
        return;
    }
    // フェーズ1: 状態取得(借用を解放してから同意ダイアログを出す)
    let Some(c) = with_app(|app| ChipCtx {
        cfg: app.cfg.clone(),
        source: app.source.clone(),
        last_img: app.last_img.clone(),
        last_focus: app.last_focus,
        last_full_img: app.last_full_img.clone(),
        last_crop_rect: app.last_crop_rect,
        origin: app.origin,
        target: app.target,
        main: app.main.0 as isize,
        anchor: app.anchor,
        cur_tr: app.cur_tr.clone(),
        recog_id: app.recog_id,
        capture_id: app.capture_id,
        held_ctx: app.held_ctx(),
    }) else {
        return;
    };

    match id {
        overlay::CHIP_COPY => {
            // 解説コピー: 解説文をコピーする (ボタンは解説表示中のみ出る)
            let text = with_app(|app| app.explanation.clone())
                .flatten()
                .unwrap_or_default();
            if !text.is_empty() {
                copy_with_feedback("解説", &text);
            }
        }
        overlay::CHIP_COPY_SRC => {
            let (src, _) = overlay::current_text();
            if !src.is_empty() {
                copy_with_feedback("原文", &src);
            }
        }
        overlay::CHIP_COPY_TR => {
            let (_, tr) = overlay::current_text();
            if let Some(t) = tr {
                copy_with_feedback("訳文", &t);
            }
        }
        overlay::CHIP_COPY_INFO => {
            let (title, path) =
                with_app(|app| (app.app_title.clone(), app.uia_path.clone())).unwrap_or_default();
            let mut text = title;
            if !path.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&path);
            }
            if !text.is_empty() {
                copy_with_feedback("対象情報", &text);
            }
        }
        overlay::CHIP_COPY_UIA_JSON => {
            // UIAノード詳細JSON全体をコピーする (SPECv0.5.4 §7)。
            // コピー時は読みやすいよう改行・インデントで整形する (SPECv0.5.4 §7b)。
            // DB保存・LLM送信の {{uia_detail}} はコンパクトのまま (整形はコピー経路のみ)。
            let json = with_app(|app| app.uia_json.clone()).unwrap_or_default();
            if !json.is_empty() {
                let pretty = serde_json::from_str::<serde_json::Value>(&json)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or(json);
                copy_with_feedback("UIAノード詳細", &pretty);
            }
        }
        overlay::CHIP_CLOSE => {
            with_app(app_state::close_overlay);
            return;
        }
        overlay::CHIP_PIN => {
            with_app(|app| {
                if app.mode != Mode::Pinned {
                    app.mode = Mode::Pinned;
                } else {
                    app.mode = Mode::ShowingHold;
                }
                sync_overlay(app);
            });
            return;
        }
        overlay::CHIP_FORCE_PIN => {
            with_app(|app| {
                if app.mode != Mode::Pinned {
                    app.mode = Mode::Pinned;
                    sync_overlay(app);
                }
            });
            return;
        }
        overlay::CHIP_IMAGE => {
            // 展開中(画像編集モード中)に再度押した場合は「編集終了」と同じ扱いにする。
            if overlay::is_editing_image() {
                if let Some((final_img, final_rect)) = overlay::finish_edit_session() {
                    commit_edited_image(final_img, final_rect);
                } else {
                    with_app(sync_overlay);
                }
                return;
            }
            // キャプチャ画像のインライン編集モードを開始する (SPECv0.4 §1-§2)
            // 編集中はホールドキーを離してもオーバーレイが閉じないよう、ピン留め状態へ移行する。
            let img = with_app(|app| {
                (
                    app.last_img.clone(),
                    app.last_full_img.clone(),
                    app.last_crop_rect,
                )
            });
            if let Some((Some(i), full, rect)) = img {
                overlay::enter_edit_mode(i, full, rect);
                with_app(|app| {
                    app.mode = Mode::Pinned;
                    sync_overlay(app);
                });
            }
            return;
        }
        overlay::CHIP_EDIT_RESTORE_FULL => {
            // アプリケーション全体画像の復元: 作業中画像を全体画像へ差し替え、これまでの
            // 矩形を選択状態にする (SPECv0.5.2追補)。
            overlay::restore_full_image();
            with_app(sync_overlay);
            return;
        }
        overlay::CHIP_EDIT_RECT => {
            overlay::set_edit_tool(overlay::EditTool::Rect);
            with_app(sync_overlay);
            return;
        }
        overlay::CHIP_EDIT_LASSO => {
            overlay::set_edit_tool(overlay::EditTool::Lasso);
            with_app(sync_overlay);
            return;
        }
        overlay::CHIP_EDIT_RESET => {
            overlay::reset_edit_selection();
            with_app(sync_overlay);
            return;
        }
        overlay::CHIP_EDIT_CANCEL => {
            // 編集終了: セッション中に変更があれば最終画像を確定して再認識する。
            // 変更が無ければ単なるキャンセルとして扱う(OCR/翻訳は再実行しない)。
            if let Some((final_img, final_rect)) = overlay::finish_edit_session() {
                commit_edited_image(final_img, final_rect);
            } else {
                with_app(sync_overlay);
            }
            return;
        }
        overlay::CHIP_EDIT_APPLY => {
            // 選択範囲を残す(旧「切り抜き」): 選択範囲でクロップして作業中画像を差し替える
            run_edit_action(overlay::apply_crop_keep_selection);
            return;
        }
        overlay::CHIP_EDIT_ERASE => {
            // 選択範囲を消す: 選択範囲の内側を隣接色で塗りつぶす(サイズは変わらない)
            run_edit_action(overlay::erase_selection_action);
            return;
        }
        overlay::CHIP_EDIT_UNDO => {
            perform_edit_undo();
            return;
        }

        // テキスト編集ポップアップ
        overlay::CHIP_EDIT_SRC => {
            chip_edit_source(c);
            return;
        }
        overlay::CHIP_TOGGLE_TR => {
            with_app(|app| {
                if !app.busy && app.results.toggle() {
                    app.mode = Mode::Pinned;
                    app.copy_notice = None;
                    app.status = None;
                    app.badge = app.results.current.as_ref().and_then(|r| r.badge.clone());
                    sync_overlay(app);
                }
            });
            return;
        }
        overlay::CHIP_EDIT_TR => {
            chip_edit_translation(c.recog_id);
            return;
        }
        overlay::CHIP_EDIT_EXP => {
            chip_edit_explanation(c.recog_id);
            return;
        }

        overlay::CHIP_SWAP_LANG => {
            chip_swap_lang(c);
            return;
        }
        overlay::CHIP_EXPLAIN => {
            chip_explain(c);
            return;
        }
        overlay::CHIP_SETTINGS => {
            let inst = with_app(|app| app.instance).unwrap_or_default();
            crate::settings::open(inst, main_hwnd());
            return;
        }
        overlay::CHIP_HELP => {
            let (title, body) = help_dialog_text(c.cfg.boss_guard);
            let title = util::to_wide(&title);
            let body = util::to_wide(&body);
            unsafe {
                let _ = MessageBoxW(
                    Some(main_hwnd()),
                    PCWSTR(body.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            return;
        }
        overlay::CHIP_OPEN_LOG => {
            let inst = with_app(|app| app.instance).unwrap_or_default();
            crate::logviewer::open(inst);
            return;
        }
        _ => {}
    }

    if id < overlay::CHIP_TR_BASE {
        // OCRエンジン切替: 保持画像で再認識→現行エンジンで再翻訳 (SPEC §8)
        switch_ocr_engine(id, c);
    } else if (overlay::CHIP_TR_BASE..overlay::CHIP_COPY).contains(&id) {
        // 翻訳エンジン切替: 現在の原文を選択エンジンで再翻訳 (SPEC §8)
        switch_tr_engine(id, c);
    } else if (overlay::CHIP_EXPLAIN_BASE..overlay::CHIP_UIA_NODE_BASE).contains(&id) {
        // 解説チップ: クリックしたプロファイルの既定解説プロンプトをそのまま送信 (SPECv0.5.2追補)
        let idx = id - overlay::CHIP_EXPLAIN_BASE;
        let Some(profile) = with_app(|app| {
            app.cfg
                .ready_api_profiles()
                .nth(idx)
                .map(|p| p.name.clone())
        })
        .flatten() else {
            return;
        };
        chip_explain_with_profile(c, profile);
    } else if id == overlay::CHIP_SELECTED_TEXT {
        // 選択中の文字列を(再)採用: 検出済みの選択テキストを原文として採用し再翻訳
        let Some(text) = with_app(|app| app.selected_text.clone())
            .flatten()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
        else {
            return;
        };
        adopt_text_and_retranslate(text, c.cur_tr, c.recog_id, c.main);
    } else if id == overlay::CHIP_CLIPBOARD {
        chip_clipboard(c);
    } else if id >= overlay::CHIP_UIA_NODE_BASE {
        // UIAパスノード選択: そのノードのテキストを原文として採用し再翻訳
        let idx = id - overlay::CHIP_UIA_NODE_BASE;
        let Some(text) = with_app(|app| app.uia_nodes.get(idx).map(|n| n.text.trim().to_string()))
            .flatten()
            .filter(|t| !t.is_empty())
        else {
            return;
        };
        adopt_text_and_retranslate(text, c.cur_tr, c.recog_id, c.main);
    }
}

/// 原文の編集ダイアログ (CHIP_EDIT_SRC): 確定した原文をDB・Appへ反映し再翻訳する
fn chip_edit_source(c: ChipCtx) {
    let (hwnd, text) = with_app(|app| (app.overlay, app.source.clone())).unwrap();
    if let Some(new_text) = crate::input_dialog::show(hwnd, "原文を編集", &text) {
        if new_text.is_empty() || new_text == c.source {
            return;
        }
        if let Some(rid) = c.recog_id {
            crate::logdb::update_recog_text(rid, &new_text);
        }
        let new_gen = with_app(|app| {
            app.source = new_text.clone();
            app.tr_pending = true;
            app.results.clear();
            // 読み取り結果(原文)が変わったので解説も破棄する (再度開けば同一なら復元される)
            app.explanation = None;
            app.explain_profile = String::new();
            app.explaining = false;
            app.mode = Mode::Pinned;
            app.status = Some("修正された原文で再翻訳中…".into());
            app.busy = true;
            sync_overlay(app);
            app.generation += 1;
            app.generation
        })
        .unwrap_or(0);

        let cfg2 = Config::load();
        let pc = prompt_ctx_from_app(&new_text);
        crate::worker::retranslate(
            new_gen,
            c.cur_tr,
            cfg2,
            new_text,
            c.main,
            c.recog_id,
            pc,
            crate::worker::PromptImage::new(c.last_full_img, c.last_crop_rect),
        );
    }
}

/// 翻訳結果の編集ダイアログ (CHIP_EDIT_TR): 確定した訳文をDB・Appへ反映する
fn chip_edit_translation(recog_id: Option<i64>) {
    let Some((hwnd, generation, text)) = with_app(|app| {
        (
            app.overlay,
            app.generation,
            app.results.text().unwrap_or_default().to_owned(),
        )
    }) else {
        return;
    };
    if let Some(new_text) = crate::input_dialog::show(hwnd, "翻訳結果を編集", &text)
        && !new_text.trim().is_empty()
        && new_text != text
    {
        with_app(|app| {
            if app.generation != generation {
                return;
            }
            let Some(view) = app.results.current.as_mut() else {
                return;
            };
            if view.text != text {
                return;
            }
            if let Some(rid) = recog_id {
                crate::logdb::update_trans_text(rid, view, &new_text);
            }
            view.text = new_text;
            app.mode = Mode::Pinned;
            sync_overlay(app);
        });
    }
}

/// 解説の編集ダイアログ (CHIP_EDIT_EXP): 確定した解説をDB・Appへ反映する
fn chip_edit_explanation(recog_id: Option<i64>) {
    let (hwnd, text) =
        with_app(|app| (app.overlay, app.explanation.clone().unwrap_or_default())).unwrap();
    if let Some(new_text) = crate::input_dialog::show(hwnd, "解説を編集", &text) {
        let prev_exp = with_app(|app| app.explanation.clone())
            .flatten()
            .unwrap_or_default();
        if !new_text.is_empty() && new_text != prev_exp {
            if let Some(rid) = recog_id {
                crate::logdb::update_explain_text(rid, &new_text);
            }
            with_app(|app| {
                app.explanation = Some(new_text);
                app.mode = Mode::Pinned;
                sync_overlay(app);
            });
        }
    }
}

/// 翻訳方向の反転 (CHIP_SWAP_LANG): en→ja ⇄ ja→en を入れ替えて再翻訳する
fn chip_swap_lang(c: ChipCtx) {
    if c.source.is_empty() {
        return;
    }
    let new_gen = with_app(|app| {
        std::mem::swap(&mut app.cfg.source_lang, &mut app.cfg.target_lang);
        app.cfg.save();
        app.generation += 1;
        app.mode = Mode::Pinned;
        app.tr_pending = true;
        app.results.clear();
        let engine_name = engine::tr_display_name(&app.cur_tr, &app.cfg);
        app.status = Some(format!("{} で翻訳中…", engine_name));
        app.busy = true;
        sync_overlay(app);
        app.generation
    })
    .unwrap_or(0);
    let cfg2 = Config::load();
    let pc = prompt_ctx_from_app(&c.source);
    crate::worker::retranslate(
        new_gen,
        c.cur_tr,
        cfg2,
        c.source,
        c.main,
        c.recog_id,
        pc,
        crate::worker::PromptImage::new(c.last_full_img, c.last_crop_rect),
    );
}

/// 解説(プロファイル別ボタン, SPECv0.5.2追補): OCR/翻訳のエンジンチップと同様、クリックした
/// プロファイルの既定解説プロンプトを編集ダイアログ無しでそのまま送信する。
fn chip_explain_with_profile(c: ChipCtx, profile: String) {
    with_app(|app| {
        app.mode = Mode::Pinned;
        sync_overlay(app);
    });
    let Some(r_id) = c.recog_id else { return };
    if c.source.is_empty() {
        return;
    }
    // 解説ボタンの手動クリックは常にLLMへ問い合わせ直す (SPECv0.5.4 §3)。
    // キャッシュ済み解説の即時表示は §2 の自動表示が担い、ここでは行わない。
    // 外部プロファイルへの解説依頼は同意を確認する (SPECv0.5.3)。
    // 全体キャプチャがあれば赤枠付きで画像も送るため、画像送信の同意も対象。
    let with_image = c.cfg.send_full_screenshot_to_llm
        && c.last_full_img.is_some()
        && c.last_crop_rect.is_some();
    if !ensure_consent_profile(&profile, with_image, &c.cfg) {
        return;
    }
    let pc = prompt_ctx_from_app(&c.source);
    let prompt = crate::worker::build_explain_prompt_for(&c.cfg, &profile, &pc).unwrap_or_default();
    if prompt.is_empty() {
        with_app(|app| {
            app.badge = Some("LLM APIが設定されていません".into());
            sync_overlay(app);
        });
        return;
    }
    let new_gen = with_app(|app| {
        app.generation += 1;
        app.mode = Mode::Pinned;
        app.status = Some(format!("LLM:{} で解説を取得中…", profile));
        app.explaining = true;
        app.busy = true;
        sync_overlay(app);
        app.generation
    })
    .unwrap_or(0);
    let cfg2 = Config::load();
    // 全体キャプチャがあれば赤枠付きで添付する (SPECv0.5.3)
    let image = crate::worker::PromptImage::new(c.last_full_img.clone(), c.last_crop_rect);
    // 手動クリックのため常にLLMへ問い合わせる (SPECv0.5.4 §3)
    crate::worker::explain(new_gen, r_id, cfg2, prompt, profile, c.main, image, true);
}

/// 解説 (CHIP_EXPLAIN): プロンプト編集ウィンドウ (モードB) を表示してから送信 (SPECv0.4.7 §2)
fn chip_explain(c: ChipCtx) {
    with_app(|app| {
        app.mode = Mode::Pinned;
        sync_overlay(app);
    });
    if let Some(r_id) = c.recog_id
        && !c.source.is_empty()
    {
        let dialog_pos = with_app(|app| {
            let mut r = RECT::default();
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(app.overlay, &mut r);
            }
            (r.left + 24, r.top + 24)
        })
        .unwrap_or_default();

        // 全プロファイルの解説テンプレートを渡す (テンプレート/送信内容の分離編集)
        let profiles: Vec<crate::prompt_edit::ProfilePrompt> = c
            .cfg
            .api_profiles
            .iter()
            .map(|p| crate::prompt_edit::ProfilePrompt {
                name: p.name.clone(),
                template: p.explain_prompt.clone(),
            })
            .collect();
        if profiles.is_empty() {
            with_app(|app| {
                app.badge = Some("LLM APIが設定されていません".into());
                sync_overlay(app);
            });
            return;
        }
        let active_idx = c
            .cfg
            .api_profiles
            .iter()
            .position(|p| p.name == c.cfg.active_api_profile)
            .unwrap_or(0);

        let pc = prompt_ctx_from_app(&c.source);
        let main_hwnd_val = c.main;
        // 送信時に赤枠付き全体キャプチャを添付するため、閉包へ引き渡す (SPECv0.5.3)
        let full_img = c.last_full_img.clone();
        let crop_rect = c.last_crop_rect;
        let prompt_image = if c.cfg.send_full_screenshot_to_llm {
            crate::worker::PromptImage::new(full_img.clone(), crop_rect)
        } else {
            None
        };
        let inst = with_app(|app| app.instance).unwrap_or_default();
        crate::prompt_edit::open(
            inst,
            main_hwnd(),
            Some(dialog_pos),
            crate::prompt_edit::PromptKind::Explain,
            profiles,
            active_idx,
            Some(pc),
            prompt_image,
            Box::new(|name, tmpl| {
                crate::prompt_edit::save_prompt_to_config(
                    crate::prompt_edit::PromptKind::Explain,
                    name,
                    tmpl,
                )
            }),
            Some(Box::new(move |edited_prompt, profile| {
                // プロンプト編集ウィンドウからの送信も、外部プロファイルなら同意を確認する
                // (SPECv0.5.3)。プロファイルはウィンドウ内で切替できるため送信時点で判定する。
                let cfg_now = Config::load();
                let with_image = cfg_now.send_full_screenshot_to_llm
                    && full_img.is_some()
                    && crop_rect.is_some();
                if !ensure_consent_profile(&profile, with_image, &cfg_now) {
                    return;
                }
                let new_gen = with_app(|app| {
                    app.generation += 1;
                    app.mode = Mode::Pinned;
                    app.status = Some(format!("LLM:{} で解説を取得中…", profile));
                    app.explaining = true;
                    app.busy = true;
                    sync_overlay(app);
                    app.generation
                })
                .unwrap_or(0);
                let cfg2 = Config::load();
                // 全体キャプチャがあれば赤枠付きで添付する (SPECv0.5.3)
                let image = crate::worker::PromptImage::new(full_img.clone(), crop_rect);
                // プロンプト編集からの送信も手動操作のため常に問い合わせる (SPECv0.5.4 §3)
                crate::worker::explain(
                    new_gen,
                    r_id,
                    cfg2,
                    edited_prompt,
                    profile,
                    main_hwnd_val,
                    image,
                    true,
                );
            })),
        );
    }
}

/// OCR/翻訳エンジンチップの押下位置から選択エンジンを解決し、利用可否と初回同意を確認する。
/// チップの並びは「固定エンジン (llm除く) + 準備済みLLMプロファイル」(overlay_layout と対)。
/// is_ocr: OCRチップ列なら true (LLMプロファイル選択時に画像送信の同意も確認する)。
/// 返り値: (選択キー, 固定エンジンか, 実際に設定するエンジンキー)。範囲外・利用不可・同意拒否は None。
fn resolve_engine_chip(
    idx: usize,
    fixed_keys: &[&str],
    cfg: &Config,
    is_ocr: bool,
) -> Option<(String, bool, String)> {
    let mut keys = Vec::new();
    for k in fixed_keys.iter() {
        if *k != "llm" {
            keys.push(k.to_string());
        }
    }
    for prof in cfg.ready_api_profiles() {
        keys.push(prof.name.clone());
    }
    let selected_key = keys.get(idx)?.clone();
    let is_fixed = fixed_keys.iter().any(|k| *k == selected_key && *k != "llm");
    let target = if is_fixed {
        selected_key.clone()
    } else {
        "llm".to_string()
    };

    let available = if is_fixed {
        cfg.engine_available(&selected_key)
    } else {
        cfg.api_profiles
            .iter()
            .find(|p| p.name == selected_key)
            .is_some_and(|p| p.is_ready())
    };
    if !available {
        with_app(|app| {
            app.status = Some(engine_unavailable_msg(&selected_key));
            sync_overlay(app);
        });
        return None;
    }
    // 初回同意: 固定エンジンは deepl/google のテキスト送信のみ該当。LLMプロファイルは
    // 外部URLのときだけ確認する (ローカルLLMは対象外; SPECv0.5.3)。
    let consent_ok = if is_fixed {
        match selected_key.as_str() {
            "deepl" | "google" => ensure_consent_send(!cfg.consent_text, false, cfg),
            _ => true,
        }
    } else {
        ensure_consent_profile(&selected_key, is_ocr, cfg)
    };
    if !consent_ok {
        return None;
    }
    Some((selected_key, is_fixed, target))
}

/// OCRエンジン切替チップ: 保持画像で再認識→現行エンジンで再翻訳 (SPEC §8)
fn switch_ocr_engine(id: usize, c: ChipCtx) {
    let idx = id - overlay::CHIP_OCR_BASE;
    let Some((selected_key, is_fixed, target_ocr)) =
        resolve_engine_chip(idx, &engine::OCR_KEYS, &c.cfg, true)
    else {
        return;
    };
    let new_gen = with_app(|app| {
        app.generation += 1;
        app.mode = Mode::Pinned;
        if is_fixed {
            app.cur_ocr = selected_key.clone();
        } else {
            app.cur_ocr = "llm".to_string();
            app.cfg.active_api_profile = selected_key.clone();
        }
        app.cfg.save();
        // 再認識→再翻訳のため両ブロックを処理中表示にする (SPECv0.5.4 §6)
        app.ocr_pending = true;
        app.tr_pending = true;
        app.results.clear();
        app.status = Some("再認識中…".into());
        app.busy = true;
        sync_overlay(app);
        app.generation
    })
    .unwrap_or(0);
    let cfg2 = Config::load();
    crate::worker::reocr(crate::worker::ReocrJob {
        generation: new_gen,
        capture_id: c.capture_id,
        img: c.last_img,
        focus: c.last_focus,
        x: c.origin.x,
        y: c.origin.y,
        target: c.target,
        ocr_engine: target_ocr,
        tr_engine: c.cur_tr,
        cfg: cfg2,
        main: c.main,
        anchor: c.anchor,
        ctx: c.held_ctx,
        force_pin: false,
        perf_label: "reocr",
        held_full_img: c.last_full_img,
        held_crop_rect: c.last_crop_rect,
        fresh_capture: false,
        log_mode: "chip",
    });
}

/// 翻訳エンジン切替チップ: 現在の原文を選択エンジンで再翻訳 (SPEC §8)
fn switch_tr_engine(id: usize, c: ChipCtx) {
    if c.source.is_empty() {
        return;
    }
    let idx = id - overlay::CHIP_TR_BASE;
    let Some((selected_key, is_fixed, target_tr)) =
        resolve_engine_chip(idx, &engine::TR_KEYS, &c.cfg, false)
    else {
        return;
    };
    let new_gen = with_app(|app| {
        app.generation += 1;
        app.mode = Mode::Pinned;
        if is_fixed {
            app.cur_tr = selected_key.clone();
        } else {
            app.cur_tr = "llm".to_string();
            app.cfg.active_api_profile = selected_key.clone();
        }
        app.cfg.save();
        let engine_name = engine::tr_display_name(&app.cur_tr, &app.cfg);
        app.status = Some(format!("{} で翻訳中…", engine_name));
        app.copy_notice = None;
        app.tr_pending = true;
        app.busy = true;
        sync_overlay(app);
        app.generation
    })
    .unwrap_or(0);
    let cfg2 = Config::load();
    let pc = prompt_ctx_from_app(&c.source);
    crate::worker::retranslate(
        new_gen,
        target_tr,
        cfg2,
        c.source,
        c.main,
        c.recog_id,
        pc,
        crate::worker::PromptImage::new(c.last_full_img, c.last_crop_rect),
    );
}

fn engine_unavailable_msg(key: &str) -> String {
    match key {
        "paddle" => "PaddleOCRのモデルが未導入です。設定画面からインストールしてください".into(),
        "local" => "ローカル翻訳モデルが未導入です。設定画面からインストールしてください".into(),
        _ => "APIキーが未設定です。設定画面で設定してください".into(),
    }
}

/// 初回同意ダイアログ (SPEC §9.2, SPECv0.5.3で送信種別ベースに再設計)。
/// need_text / need_image は「この操作で新たに同意が必要な種別」。両方 false なら何もせず true。
/// 同意が得られたら config へ永続化し、App 側の設定も更新する。拒否なら false。
fn ensure_consent_send(need_text: bool, need_image: bool, _cfg: &Config) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_YESNO, MessageBoxW};
    if !need_text && !need_image {
        return true;
    }
    let msg = if need_image {
        w!(
            "この操作はキャプチャ画像とテキスト・言語設定を外部サービスへ送信します。\n初回のみ確認しています。許可しますか?"
        )
    } else {
        w!(
            "この操作は読み取ったテキストと関連情報(アプリ名・ウィンドウタイトル等)を外部サービスへ送信します。\n初回のみ確認しています。許可しますか?"
        )
    };
    let r = unsafe { MessageBoxW(Some(main_hwnd()), msg, w!("外部送信の同意"), MB_YESNO) };
    if r == IDYES {
        let mut c = Config::load();
        if need_text {
            c.consent_text = true;
        }
        if need_image {
            c.consent_image = true;
            // 画像には文字が写るため、画像同意はテキスト同意を内包する
            c.consent_text = true;
        }
        c.save();
        with_app(|app| app.cfg = c);
        true
    } else {
        false
    }
}

/// 指定プロファイルの呼び出しに必要な同意を確認する (SPECv0.5.3)。
/// ローカル(非外部)プロファイルは同意不要。with_image は画像を送る操作 (LLM統合OCR等) のとき true。
fn ensure_consent_profile(profile_name: &str, with_image: bool, cfg: &Config) -> bool {
    let Some(prof) = cfg.api_profiles.iter().find(|p| p.name == profile_name) else {
        return true;
    };
    if !prof.is_external() {
        return true;
    }
    ensure_consent_send(!cfg.consent_text, with_image && !cfg.consent_image, cfg)
}

fn copy_message(label: &str, text: &str, write: impl FnOnce(&str) -> bool) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    Some(if write(text) {
        format!("{label}をコピーしました")
    } else {
        "コピーできませんでした".into()
    })
}

fn copy_with_feedback(label: &str, text: &str) {
    if let Some(message) = copy_message(label, text, |t| util::set_clipboard_text(main_hwnd(), t)) {
        with_app(|app| {
            app.copy_notice = Some((message, std::time::Instant::now()));
            sync_overlay(app);
        });
    }
}

#[cfg(test)]
mod copy_tests {
    use super::copy_message;

    #[test]
    fn preserves_original_spacing_on_success() {
        let result = copy_message("訳文", "  設定\n", |s| {
            assert_eq!(s, "  設定\n");
            true
        });
        assert_eq!(result.as_deref(), Some("訳文をコピーしました"));
    }

    #[test]
    fn busy_clipboard_never_reports_success() {
        for label in ["原文", "訳文", "解説", "対象情報", "UIAノード詳細"] {
            let result = copy_message(label, "sample", |_| false);
            assert_eq!(result.as_deref(), Some("コピーできませんでした"));
        }
    }

    #[test]
    fn empty_translation_never_touches_clipboard() {
        for text in ["", " \n\t"] {
            assert_eq!(copy_message("訳文", text, |_| panic!()), None);
        }
    }
}

#[cfg(test)]
mod help_dialog_tests {
    use super::help_dialog_text;

    #[test]
    fn boss_guard有効時は使い方画面から製品名を隠す() {
        let (title, body) = help_dialog_text(true);
        assert_eq!(title, "使い方");
        assert!(!body.contains("FocusTranslator"));
        assert!(body.contains("スクリーンショット添付"));
    }

    #[test]
    fn 通常時は使い方画面に製品名を表示する() {
        let (title, body) = help_dialog_text(false);
        assert_eq!(title, "FocusTranslatorの使い方");
        assert!(body.starts_with("FocusTranslatorの使い方"));
    }
}
