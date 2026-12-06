// Focus Translator v0.3 — カーソル位置翻訳ツール (FocusTranslator_SPECv0.3.md 準拠)
// 右Ctrlホールド中のみ、マウスポインタ直下のテキスト1行を認識・翻訳して
// カーソル近傍にオーバーレイ表示するタスクトレイ常駐ツール。
#![windows_subsystem = "windows"]

mod app_state;
mod capture;
mod capture_plan;
mod chip_handler;
mod clipboard_text;
mod config;
mod copy_recognition;
mod copy_shortcuts;
mod detect;
mod engine;
mod gpu_detect;
mod image_edit;
mod image_preview;
mod input_dialog;
mod llama_install;
mod llama_server;
mod llama_variant_dialog;
mod llm_api;
mod llm_cli;
mod logdb;
mod logviewer;
mod management;
mod management_pipe;
mod markdown;
mod ocr;
mod ocr_priority_dialog;
mod oneocr;
mod onnx_translate;
mod onnx_translate_install;
mod overlay;
mod overlay_layout;
mod paddle_install;
mod paddle_ocr;
mod prompt_edit;
mod region;
mod settings;
#[cfg(test)]
mod test_util;
mod text_capture;
mod translate;
mod tray;
mod ui_helpers;
mod uia;
mod util;
mod window_title;
mod worker;

use config::Config;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, RegisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DispatchMessageW, GetMessageW, IsDialogMessageW,
    MB_ICONWARNING, MB_OK, MSG, MessageBoxW, RegisterClassW, SetTimer, TranslateMessage, WNDCLASSW,
    WS_OVERLAPPED,
};
use windows::core::w;

fn main() {
    // アンインストール時のクリーンアップ (SPECv0.5.4 §19)。インストーラの [UninstallRun] から
    // 呼ばれ、実行中の本体を終了し LLMサーバーを停止してから即終了する (多重起動判定より前)。
    if std::env::args().any(|a| a == "--uninstall-cleanup") {
        run_uninstall_cleanup();
        return;
    }

    // 多重起動防止
    // 設定リセットによる自己再起動 (--restart-wait) は、旧プロセスがミューテックスを
    // 解放し終える前に起動してしまう可能性があるため、既存プロセスありと判定されても
    // 短時間リトライしてから諦める。通常の多重起動時はリトライ対象外で即終了する。
    let restart_wait = std::env::args().any(|a| a == "--restart-wait");
    let hidden = management::hidden_startup();
    let passive = management::passive();
    let mutex_id = if management::settings_directory().is_some() {
        format!("FocusTranslator_Singleton.{}", management::tool_id())
    } else {
        "FocusTranslator_Singleton".into()
    };
    let mutex_name = util::to_wide(&mutex_id);
    unsafe {
        let mut mutex = CreateMutexW(None, false, windows::core::PCWSTR(mutex_name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // 重複と判定されたハンドルはこの時点で閉じる。閉じずに次のCreateMutexWで
            // 上書きすると、そのハンドル自体がミューテックスを生かし続けてしまい、
            // 旧プロセスがとっくに終了していても ERROR_ALREADY_EXISTS が解消されない
            // (自分自身の未クローズハンドルによる自己デッドロック)。
            if let Ok(h) = mutex {
                let _ = CloseHandle(h);
            }
            if !restart_wait {
                if !hidden {
                    management::show_existing();
                }
                return;
            }
            let mut acquired = false;
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                mutex = CreateMutexW(None, false, windows::core::PCWSTR(mutex_name.as_ptr()));
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    acquired = true;
                    break;
                }
                if let Ok(h) = mutex {
                    let _ = CloseHandle(h);
                }
            }
            if !acquired {
                return;
            }
        }
        let _ = mutex;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    std::panic::set_hook(Box::new(|info| {
        util::app_log(&format!("panic: {info}"));
    }));

    let instance: HINSTANCE = unsafe {
        HINSTANCE(
            GetModuleHandleW(None)
                .map(|m| m.0)
                .unwrap_or(std::ptr::null_mut()),
        )
    };
    let mut cfg = Config::load();
    overlay_layout::apply_theme(&cfg.overlay_theme);

    // ローカルLLMモデル/mmprojが、既定の管理下ディレクトリ(導入予定の置き場所)に
    // 既にあるのに設定値が空欄のままなら、起動時に自動入力する (SPECv0.5.5)。
    // (「ダウンロード」ボタンを押さずファイルを直接配置した場合や、旧バージョンで
    // 導入した後にこのフィールドが未設定のまま残っているケースを拾うため)
    {
        let mut changed = false;
        if cfg.llama_model_path.trim().is_empty() && llama_install::model_installed() {
            cfg.llama_model_path = llama_install::model_path().to_string_lossy().into_owned();
            changed = true;
        }
        if cfg.llama_mmproj_path.trim().is_empty() && llama_install::mmproj_installed() {
            cfg.llama_mmproj_path = llama_install::mmproj_path().to_string_lossy().into_owned();
            changed = true;
        }
        if changed {
            cfg.save();
        }
    }

    // メイン(非表示)ウィンドウ
    let main = unsafe {
        let class_wide = util::to_wide(&management::window_class());
        let class = windows::core::PCWSTR(class_wide.as_ptr());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(app_state::wndproc),
            hInstance: instance,
            hIcon: app_state::app_icon(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let title = util::to_wide(util::app_display_name(cfg.boss_guard));
        CreateWindowExW(
            Default::default(),
            class,
            windows::core::PCWSTR(title.as_ptr()),
            WS_OVERLAPPED,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
        .expect("メインウィンドウの作成に失敗")
    };

    let overlay = overlay::create(instance, cfg.boss_guard);
    tray::add_icon(main);

    // 範囲指定ホットキー (SPEC §11: 衝突時は通知)
    let (mods, vk) = cfg.region_hotkey_parsed();
    unsafe {
        if !passive
            && RegisterHotKey(
                Some(main),
                app_state::HOTKEY_REGION,
                HOT_KEY_MODIFIERS(mods | app_state::MOD_NOREPEAT_VALUE),
                vk,
            )
            .is_err()
        {
            if hidden {
                util::app_log(
                    "範囲指定ホットキーを登録できませんでした。既存の割り当てを確認してください。",
                );
            } else {
                MessageBoxW(
                    Some(main),
                    w!(
                        "範囲指定ホットキーを登録できませんでした。他のアプリと衝突しています。設定画面で変更してください。"
                    ),
                    util::display_name_pcwstr(),
                    MB_OK | MB_ICONWARNING,
                );
            }
        }
        SetTimer(Some(main), app_state::TIMER_POLL, cfg.poll_ms, None);
    }

    if !hidden && !cfg.first_launch_done {
        unsafe {
            let msg = windows::core::HSTRING::from(
                "初回起動です。\n高精度な画面認識(PaddleOCR)と、ONNX翻訳モデルをダウンロードしますか？\n（※画面認識は標準でOneOCR(Windows 11内蔵)を使用します。ONNXを導入しないとローカル翻訳ができません）",
            );
            let title_w = util::to_wide(&format!(
                "{} - 初回セットアップ",
                util::app_display_name(cfg.boss_guard)
            ));
            let title = windows::core::PCWSTR(title_w.as_ptr());
            let result = MessageBoxW(
                Some(main),
                &msg,
                title,
                windows::Win32::UI::WindowsAndMessaging::MB_YESNO
                    | windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
            );
            if result == windows::Win32::UI::WindowsAndMessaging::IDYES {
                settings::open(instance, main);
            }
        }
        cfg.first_launch_done = true;
        cfg.save();
    }

    // ローカルLLMサーバーの自動起動 (SPECv0.5.2追補)。導入済みのときのみ、起動完了を
    // 待たずバックグラウンドスレッドで起動を試みる (モデル読込に数十秒かかりうるため)。
    if !passive && cfg.llama_auto_start && llama_install::installed() {
        let port = cfg.llama_port;
        let model = llama_install::resolve_model_path(&cfg.llama_model_path);
        // mmprojが存在すれば画像入力対応(VLM)込みで起動する。無ければテキスト専用。
        let mmproj = Some(llama_install::resolve_mmproj_path(&cfg.llama_mmproj_path))
            .filter(|p| p.is_file());
        if model.is_file() {
            std::thread::spawn(move || {
                if let Err(e) = llama_server::start(port, &model, mmproj.as_deref()) {
                    util::app_log(&format!("llama_server auto-start failed: {e}"));
                }
            });
        }
    }

    app_state::init(cfg, instance, main, overlay);
    if !passive {
        app_state::with_app(|app| text_capture::configure(&app.cfg, instance, main));
    }
    let endpoint = match management::Endpoint::start() {
        Ok(endpoint) => endpoint,
        Err(error) => {
            util::app_log(&error);
            return;
        }
    };
    let origin = management::launch_origin();
    if !hidden {
        settings::open(instance, main);
    }

    // メッセージループ
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            for event in endpoint.poll() {
                match event {
                    management::Event::Request(call) => {
                        if std::time::Instant::now() >= call.deadline {
                            continue;
                        }
                        let blocked = settings::is_open()
                            || logviewer::is_open()
                            || text_capture::active()
                            || app_state::with_app(|app| {
                                app.busy || app.explaining || app.mode != app_state::Mode::Idle
                            })
                            .unwrap_or(true);
                        let (result, detail) = management::validate(&call.request, blocked);
                        if result == "completed" && call.request.command == "show" {
                            settings::open(instance, main);
                        }
                        call.respond(result, detail, &origin);
                    }
                    management::Event::Stop(deadline) => {
                        if std::time::Instant::now() < deadline {
                            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(main);
                        }
                    }
                }
            }
            if settings::is_open() && IsDialogMessageW(settings::hwnd(), &msg).as_bool() {
                continue;
            }
            if logviewer::is_open() && IsDialogMessageW(logviewer::hwnd(), &msg).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    text_capture::shutdown();
}

/// アンインストール時のクリーンアップ (SPECv0.5.4 §19)。
/// 実行中の本体プロセス(自分以外)を終了し、LLMサーバー(llama-server)を停止する。
/// %APPDATA%\FocusTranslator 配下のデータ削除はインストーラ側 (installer.iss の Pascal) が
/// 利用者への確認のうえ行うため、ここではプロセス/サーバーの停止のみ担当する。
fn run_uninstall_cleanup() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // 実行中の本体プロセス(このクリーンアップ自身のPIDは除く)を終了する
    let self_pid = std::process::id();
    let _ = std::process::Command::new("taskkill")
        .args([
            "/F",
            "/IM",
            "focus-translator.exe",
            "/FI",
            &format!("PID ne {self_pid}"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    // 本体終了が反映されるのを少し待ってから、LLMサーバーを停止する
    std::thread::sleep(std::time::Duration::from_millis(600));
    let cfg = Config::load();
    let _ = llama_server::stop(cfg.llama_port);
}
