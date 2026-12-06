// 設定画面 (SPEC §12)
use crate::config::Config;
use crate::ui_helpers::*;
use crate::util::{self, to_wide};
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, GetSysColorBrush, HDC, HFONT, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, IDC_ARROW,
    IsWindow, LoadCursorW, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO,
    MessageBoxW, PostMessageW, RegisterClassW, SM_CYSCREEN, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
    SetForegroundWindow, SetWindowTextW, ShowWindow, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLORSTATIC, WM_DESTROY, WNDCLASSW, WS_CAPTION, WS_EX_TOPMOST, WS_SYSMENU,
};
use windows::core::{PCWSTR, w};

const IDC_HOLDKEY: i32 = 101;
const IDC_HOLDKEY2: i32 = 187;
const IDC_POLL: i32 = 102;
const IDC_HOTKEY: i32 = 103;
const IDC_OCR: i32 = 104;
const IDC_TR: i32 = 105;
const IDC_LANG: i32 = 106;
const IDC_DEEPL: i32 = 107;
const IDC_GOOGLE: i32 = 108;
const IDC_PROF_LIST: i32 = 109;
const IDC_PROF_NEW: i32 = 110;
const IDC_AUTOSTART: i32 = 113;
const IDC_PERFLOG: i32 = 114;
const IDC_CONSENT_RESET: i32 = 115;
const IDC_CLOSE: i32 = 118;
const IDC_PADDLE_STATUS: i32 = 121;
const IDC_PADDLE_INSTALL: i32 = 122;
const IDC_ONNX_STATUS: i32 = 123;
const IDC_ONNX_INSTALL: i32 = 124;
const IDC_DEEPL_URL: i32 = 125;
const IDC_GOOGLE_URL: i32 = 126;
const IDC_SRCLANG: i32 = 128;
const IDC_LOG_ENABLED: i32 = 129;
const IDC_DEBUG_MODE: i32 = 130;
const IDC_LOG_MAX: i32 = 131;
/// 選択中のプロファイルを複製するボタン (SPECv0.5.5: 別名保存の置き換え)
const IDC_PROF_DUP: i32 = 132;
const IDC_PROF_DEL: i32 = 133;
const IDC_PROF_NAME: i32 = 134;
const IDC_OPEN_LOG: i32 = 135;
const IDC_PROF_MODEL: i32 = 137;
const IDC_PROF_URL: i32 = 138;
const IDC_PROF_KEY: i32 = 139;
const IDC_PROF_TYPE: i32 = 140;
const IDC_DETECT_MODE: i32 = 145;
const IDC_DETECT_KEY: i32 = 146;
const IDC_DETECT_KEY2: i32 = 188;
/// キャプチャキーとプレビューキーの競合をモーダル表示せず案内する赤字ラベル。
const IDC_KEY_CONFLICT: i32 = 189;
const IDC_TEXT_CAPTURE_KEY: i32 = 190;
const IDC_INSTANT_TEXT: i32 = 191;
const IDC_INSTANT_IMAGE: i32 = 192;
const TEXT_CAPTURE_KEYS: [&str; 8] = [
    "F8", "F9", "F10", "RCtrl", "LCtrl", "RShift", "RAlt", "なし",
];
const IDC_PREVIEW_DETECT_MODE: i32 = 147;
const IDC_PIN_HOLD: i32 = 151;
/// プロンプト編集ウィンドウを開くボタン (SPECv0.4.7 §6.1)
const IDC_PROMPT_TR_BTN: i32 = 152;
const IDC_PROMPT_OCR_BTN: i32 = 153;
const IDC_PROMPT_EXP_BTN: i32 = 154;
const IDC_OCR_EXP: i32 = 155;
const IDC_TR_EXP: i32 = 156;
/// 選択中のプロファイルを既定LLMプロファイルにするボタン (OCR/翻訳/解説すべてで共用するため
/// LLMプロファイル設定グループ側に配置する)
const IDC_PROF_SET_DEFAULT: i32 = 157;
const IDC_RESET_SETTINGS: i32 = 158;
/// オーバーレイの配色テーマ (Windows既定/ライト/ダーク)
const IDC_OVERLAY_THEME: i32 = 159;
/// OneOCRが現PCで使用可能かの判定結果表示
const IDC_ONEOCR_STATUS: i32 = 160;
/// ローカルLLM (llama.cpp) 関連コントロール (SPECv0.5.2追補)
const IDC_LLAMA_BIN_STATUS: i32 = 161;
const IDC_LLAMA_BIN_INSTALL: i32 = 162;
const IDC_LLAMA_MODEL_STATUS: i32 = 163;
/// モデルの自動ダウンロード(既定の管理下ディレクトリへ導入)
const IDC_LLAMA_MODEL_INSTALL: i32 = 164;
const IDC_LLAMA_PORT: i32 = 165;
const IDC_LLAMA_TOGGLE: i32 = 166;
const IDC_LLAMA_SERVER_STATUS: i32 = 167;
const IDC_LLAMA_AUTOSTART: i32 = 168;
/// 既存GGUFファイルのパス(LM Studio等で導入済みのモデルを再利用する場合に指定)
const IDC_LLAMA_MODEL_PATH: i32 = 169;
/// ファイル選択ダイアログでモデルファイルを選ぶボタン
const IDC_LLAMA_MODEL_BROWSE: i32 = 170;
/// 左下欄外のバージョン情報表示 (SPECv0.5.2追補)
const IDC_VERSION_INFO: i32 = 171;
const IDC_GITHUB_LINK: i32 = 172;
/// mmproj (画像入力/VLM対応) 関連コントロール (SPECv0.5.2追補)。ローカルLLMサーバーは
/// 1プロセスで、mmprojファイルが指定されていれば同一ポートのまま画像入力にも対応する。
const IDC_LLAMA_MMPROJ_STATUS: i32 = 173;
const IDC_LLAMA_MMPROJ_INSTALL: i32 = 174;
const IDC_LLAMA_MMPROJ_PATH: i32 = 175;
const IDC_LLAMA_MMPROJ_BROWSE: i32 = 176;
/// プロファイル単位の最大応答トークン数 (SPECv0.5.3)
const IDC_PROF_MAXTOK: i32 = 177;
/// 「更新を確認」ボタン (releasesページを開く。SPECv0.5.4 §11)
const IDC_CHECK_UPDATE: i32 = 178;
/// LLMプロファイルの【キーを入手】ボタン (種別に応じたAPIキー取得ページを開く。SPECv0.5.5)
const IDC_PROF_KEY_URL: i32 = 179;
/// 導入済みllama.cppビルド種別の表示 (SPECv0.5.5)
const IDC_LLAMA_VARIANT_STATUS: i32 = 180;
/// 導入済みllama.cppを停止して削除するボタン (SPECv0.5.5)
const IDC_LLAMA_BIN_DELETE: i32 = 181;
/// LLMプロファイルのモデル取得ボタン・結果表示。API/CLI種別ごとの方法で候補を取得する。
const IDC_PROF_TEST_CONN: i32 = 182;
const IDC_PROF_CONN_STATUS: i32 = 183;
/// アプリ別の動作設定 (OCR優先/実行しない) ダイアログを開くボタン (SPECv0.5.5 §2)
const IDC_OCR_PRIORITY_APPS: i32 = 184;
/// アプリ名・開発者名を空白表示へ切り替えるBossGuard。
const IDC_BOSS_GUARD: i32 = 185;
/// LLMプロンプトへ赤枠付きの対象アプリ全体画像を添付する設定。
const IDC_SEND_FULL_SCREENSHOT_TO_LLM: i32 = 186;

/// エディットコントロールの通知コード (windows クレートに定義がないもの)
const EN_KILLFOCUS: u32 = 0x0200;
const BN_CLICKED: u32 = 0;
const CBN_KILLFOCUS: u32 = 4;

/// インストールスレッドからの完了通知 (settings ウィンドウ限定のメッセージ)
const WM_PADDLE_DONE: u32 = WM_APP + 10;
const WM_ONNX_DONE: u32 = WM_APP + 11;
const WM_LLAMA_BIN_DONE: u32 = WM_APP + 12;
const WM_LLAMA_MODEL_DONE: u32 = WM_APP + 13;
const WM_LLAMA_SERVER_DONE: u32 = WM_APP + 14;
/// モデルダウンロードの進捗通知 (10秒おき。lparamにBox<String>の進捗ラベル)
const WM_LLAMA_MODEL_PROGRESS: u32 = WM_APP + 15;
const WM_LLAMA_MMPROJ_DONE: u32 = WM_APP + 16;
const WM_LLAMA_MMPROJ_PROGRESS: u32 = WM_APP + 17;
/// llama.cpp本体ダウンロードの進捗通知 (SPECv0.5.3: モデル導入と同じ形式)
const WM_LLAMA_BIN_PROGRESS: u32 = WM_APP + 18;
/// 「更新を確認」の結果通知 (SPECv0.5.5)。wparam: 0=エラー(lparamにBox\<String\>) /
/// 1=更新完了 / 2=既に最新版 / 3=ユーザーが更新をキャンセル。
const WM_LLAMA_BIN_UPDATE_RESULT: u32 = WM_APP + 19;
/// LLMプロファイル疎通確認の結果通知 (SPECv0.5.5)。wparam: 0=失敗 / 1=成功。
/// lparamにBox\<String\>(表示用メッセージ)。
const WM_PROF_CONN_RESULT: u32 = WM_APP + 20;
/// 各APIキーの発行ページ(実際に確認済みの現行URL)
const DEEPL_KEY_URL: &str = "https://www.deepl.com/en/your-account/keys";
const GOOGLE_KEY_URL: &str = "https://console.cloud.google.com/apis/credentials";
/// 左下欄外のバージョン情報 (SPECv0.5.2追補)。アプリ名は正式名に統一 (SPECv0.5.4 §17)。
const APP_UPDATE_DATE: &str = "2026/11/22";
/// 開発者名 (SPECv0.5.4 §17)
const APP_DEVELOPER: &str = "Kotorichun";
/// 「使い方」ボタンで開くリポジトリルート (README表示。SPECv0.5.4 §11)
const GITHUB_REPO_URL: &str =
    "https://github.com/KotorinChunChun/FocusTranslator/blob/master/README.md";
/// 「更新を確認」ボタンで開くreleasesページ (SPECv0.5.4 §11)
const GITHUB_RELEASES_PAGE_URL: &str =
    "https://github.com/KotorinChunChun/FocusTranslator/releases";

const KEY_OPTIONS: [&str; 14] = [
    "なし", "Ctrl", "LCtrl", "RCtrl", "Shift", "LShift", "RShift", "Alt", "LAlt", "RAlt", "Win",
    "LWin", "RWin", "F8",
];
const OCR_KEYS: [&str; 4] = ["oneocr", "win", "paddle", "llm"];
const OCR_DISP: [&str; 4] = [
    "OneOCR (oneocr.dll)",
    "Windows.Media.Ocr.dll",
    "PaddleOCR",
    "LLM(プロファイル)",
];
const TR_KEYS: [&str; 4] = ["local", "deepl", "google", "llm"];
const TR_DISP: [&str; 4] = ["ローカルONNX", "DeepL", "Google", "LLM(プロファイル)"];
const LANGS: [&str; 2] = ["ja", "en"];
const THEME_KEYS: [&str; 3] = ["system", "light", "dark"];
const THEME_DISP: [&str; 3] = ["Windows既定", "ライト", "ダーク"];

thread_local! {
    static WND: RefCell<isize> = const { RefCell::new(0) };
    static REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static FONT: RefCell<isize> = const { RefCell::new(0) };
    static PROFILES: RefCell<Vec<crate::config::ApiProfile>> = const { RefCell::new(Vec::new()) };
    /// 既定LLMプロファイル名 (OCR/翻訳/解説共通)。【既定にする】ボタンでのみ変更する。
    static DEFAULT_PROFILE: RefCell<String> = const { RefCell::new(String::new()) };
    /// ウィンドウ破棄中フラグ: 子コントロール破棄過程の EN_KILLFOCUS で
    /// 不完全なUI状態が自動保存されるのを防ぐ。
    static CLOSING: RefCell<bool> = const { RefCell::new(false) };
}

pub fn hwnd() -> HWND {
    HWND(WND.with(|w| *w.borrow()) as *mut _)
}

pub fn is_open() -> bool {
    let h = hwnd();
    !h.is_invalid() && unsafe { IsWindow(Some(h)).as_bool() }
}

pub fn open(instance: HINSTANCE, _main: HWND) {
    if is_open() {
        unsafe {
            let h = hwnd();
            populate_key_combos(h, &Config::load());
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    unsafe {
        let class = w!("FocusTranslatorSettings");
        REGISTERED.with(|r| {
            if !*r.borrow() {
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(wndproc),
                    hInstance: instance,
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    hIcon: crate::app_state::app_icon(),
                    hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                        (COLOR_BTNFACE.0 + 1) as usize as *mut _,
                    ),
                    lpszClassName: class,
                    ..Default::default()
                };
                RegisterClassW(&wc);
                *r.borrow_mut() = true;
            }
        });
        // 3列レイアウト (SPECv0.4 §5): グループボックスの実サイズ(LAYOUT_CLIENT_W/H)から
        // AdjustWindowRectEx で過不足のないウィンドウサイズを算出する (無駄な余白を残さない)。
        let style = WS_CAPTION | WS_SYSMENU;
        let ex_style = WS_EX_TOPMOST;
        let mut rect = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: LAYOUT_CLIENT_W,
            bottom: LAYOUT_CLIENT_H,
        };
        let _ = windows::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx(
            &mut rect, style, false, ex_style,
        );
        let (win_w, win_h) = (rect.right - rect.left, rect.bottom - rect.top);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let win_y = 10;
        let win_h = win_h.min(screen_h - 40);
        let boss_guard = Config::load().boss_guard;
        let title_w = to_wide(&crate::window_title::WindowTitle::create_with_branding(
            "設定", boss_guard,
        ));
        if let Ok(h) = CreateWindowExW(
            ex_style,
            class,
            PCWSTR(title_w.as_ptr()),
            style,
            CW_USEDEFAULT,
            win_y,
            win_w,
            win_h,
            None,
            None,
            Some(instance),
            None,
        ) {
            WND.with(|w| *w.borrow_mut() = h.0 as isize);
            build_controls(h, instance);
            populate(h);
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
        }
    }
}

// レイアウト定数 (SPECv0.4 §5.1 3列レイアウト): グループ1・3 (各列の上段) は高さを揃え、
// グループ2・4 (各列の下段) も高さを揃えて、枠線の下端が列間でぴたり一致するようにする。
// これらの数値から必要な最小ウィンドウサイズを算出し (LAYOUT_CLIENT_W/H)、open() で
// AdjustWindowRectEx により過不足のないウィンドウサイズへ変換する。
const PAD: i32 = 10;
const COL_W: i32 = 408;
const STEP: i32 = 30;
const GTOP: i32 = 22; // グループ枠タイトル分のオフセット
const LAYOUT_COL_X: [i32; 3] = [PAD, PAD * 2 + COL_W, PAD * 3 + COL_W * 2];
const GROUP_GAP: i32 = 8; // 同列内でグループを縦に並べる際の間隔

const GROUP1_Y: i32 = 8;
// グループ5(LLMプロファイル設定)と高さを揃え、3列とも上段グループの下端・下段グループの
// 開始Y座標が一致するようにする(SPECv0.5.5: 実際の内容はグループ1・3の方が短いため、
// その分の余白は下側に残る。列を跨いだ見た目の統一を優先した実機フィードバックによる)。
const GROUP1_H: i32 = GROUP5_H;
const GROUP3_Y: i32 = GROUP1_Y;
const GROUP3_H: i32 = GROUP1_H; // グループ1と下端を揃える

const GROUP2_Y: i32 = GROUP1_Y + GROUP1_H + GROUP_GAP;
const GROUP2_H: i32 = GROUP6_H; // グループ6と高さを揃える(下端も3列とも一致する)
const GROUP4_Y: i32 = GROUP3_Y + GROUP3_H + GROUP_GAP;
const GROUP4_H: i32 = GROUP2_H; // グループ2と下端を揃える

const GROUP5_Y: i32 = 8;
const GROUP5_H: i32 = 302; // 左列のショートカット設定を含む上段の共通高さ
const GROUP6_Y: i32 = GROUP5_Y + GROUP5_H + GROUP_GAP;
const GROUP6_H: i32 = 296; // 9行 (最終行はチェックボックス) + 下余白14 (SPECv0.5.5で削除ボタン行を追加)

/// 全列の下端のうち最も低い位置 (この直下に閉じるボタン行を置く)
const LAYOUT_CONTENT_BOTTOM: i32 = {
    let left = GROUP2_Y + GROUP2_H;
    let mid = GROUP4_Y + GROUP4_H;
    let right = GROUP6_Y + GROUP6_H;
    let m = if left > mid { left } else { mid };
    if m > right { m } else { right }
};
const LAYOUT_BTN_Y: i32 = LAYOUT_CONTENT_BOTTOM + 16;
const LAYOUT_BTN_H: i32 = 26;
const LAYOUT_CLIENT_W: i32 = LAYOUT_COL_X[2] + COL_W + PAD;
const LAYOUT_CLIENT_H: i32 = LAYOUT_BTN_Y + LAYOUT_BTN_H + 14;

/// BS_GROUPBOX でカテゴリ枠を作る (SPECv0.4 §5.1)
fn group(h: HWND, inst: HINSTANCE, text: &str, x: i32, y: i32, w: i32, ht: i32) {
    const BS_GROUPBOX: u32 = 0x0000_0007;
    ctl(
        h,
        inst,
        w!("BUTTON"),
        text,
        WINDOW_STYLE(BS_GROUPBOX),
        x,
        y,
        w,
        ht,
        0,
    );
}

fn build_controls(h: HWND, inst: HINSTANCE) {
    // 3列レイアウト (SPECv0.4 §5.1): 左=操作/OCR、中=翻訳/その他、右=LLMプロファイル
    // グループ1・3 (各列の上段) は高さを揃えて下端を一致させ、グループ2・4 (各列の下段)
    // も高さを揃えて下端を一致させる。ウィンドウサイズは open() 側でこの下端に合わせて
    // 計算する (AdjustWindowRectEx) ため、ここでの数値がそのまま余白の詰まり具合を決める。
    let col_x = LAYOUT_COL_X;
    let inner = |cx: i32| cx + 12; // グループ内の左端
    let key_w = 160;

    // ---- 左列 グループ1: 操作 ----
    {
        let gx = col_x[0];
        let lx = inner(gx);
        let cx = gx + 152;
        group(h, inst, "1. 操作", gx, GROUP1_Y, COL_W, GROUP1_H);
        let mut y = GROUP1_Y + GTOP;
        label(h, inst, "キャプチャキー", lx, y + 2, 130);
        combo(h, inst, cx, y, 70, IDC_HOLDKEY);
        combo(h, inst, cx + 78, y, 70, IDC_HOLDKEY2);
        checkbox(h, inst, "領域表示", cx + 156, y + 2, 88, IDC_DETECT_MODE);
        y += STEP;
        label(h, inst, "プレビューキー", lx, y + 2, 130);
        combo(h, inst, cx, y, 70, IDC_DETECT_KEY);
        combo(h, inst, cx + 78, y, 70, IDC_DETECT_KEY2);
        checkbox(
            h,
            inst,
            "領域表示",
            cx + 156,
            y + 2,
            88,
            IDC_PREVIEW_DETECT_MODE,
        );
        y += STEP;
        label(h, inst, "テキストキャプチャキー", lx, y + 2, 140);
        combo(h, inst, cx, y, 90, IDC_TEXT_CAPTURE_KEY);
        y += STEP;
        label(h, inst, "文字コピーのキー", lx, y + 2, 140);
        edit(h, inst, cx, y, 228, IDC_INSTANT_TEXT);
        y += STEP;
        label(h, inst, "画像コピーのキー", lx, y + 2, 140);
        edit(h, inst, cx, y, 228, IDC_INSTANT_IMAGE);
        y += STEP;
        ctl(
            h,
            inst,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            lx,
            y + 2,
            COL_W - 24,
            20,
            IDC_KEY_CONFLICT,
        );
        y += STEP;
        label(h, inst, "範囲指定ホットキー", lx, y + 2, 130);
        edit(h, inst, cx, y, 160, IDC_HOTKEY);
        y += STEP;
        label(h, inst, "監視周期 (ms)", lx, y + 2, 130);
        edit(h, inst, cx, y, 60, IDC_POLL);
        y += STEP;
        label(h, inst, "ピン留め長押し時間 (秒)", lx, y + 2, 130);
        edit(h, inst, cx, y, 60, IDC_PIN_HOLD);
    }

    // ---- 左列 グループ2: システム設定 (旧 5. その他の設定) ----
    {
        let gx = col_x[0];
        let lx = inner(gx);
        group(h, inst, "2. システム設定", gx, GROUP2_Y, COL_W, GROUP2_H);
        let mut y = GROUP2_Y + GTOP;
        checkbox(h, inst, "自動起動（本体で設定）", lx, y, 170, IDC_AUTOSTART);
        unsafe {
            let _ = EnableWindow(
                windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_AUTOSTART)
                    .unwrap_or_default(),
                false,
            );
        }
        checkbox(h, inst, "計測ログを有効化", lx + 180, y, 160, IDC_PERFLOG);
        y += STEP;
        checkbox(
            h,
            inst,
            "BossGuard（アプリ名・開発者名を隠す）",
            lx,
            y,
            320,
            IDC_BOSS_GUARD,
        );
        y += STEP;
        checkbox(
            h,
            inst,
            "実行ログを記録 (原文/訳文を平文保存)",
            lx,
            y,
            300,
            IDC_LOG_ENABLED,
        );
        y += STEP;
        checkbox(
            h,
            inst,
            "デバッグモード (OCR画像をPNG保存)",
            lx,
            y,
            280,
            IDC_DEBUG_MODE,
        );
        y += STEP;
        checkbox(
            h,
            inst,
            "アプリ全体のスクリーンショットをLLMに送信する",
            lx,
            y,
            370,
            IDC_SEND_FULL_SCREENSHOT_TO_LLM,
        );
        y += STEP;
        label(h, inst, "保持上限", lx, y + 2, 60);
        edit(h, inst, lx + 66, y, 70, IDC_LOG_MAX);
        button(
            h,
            inst,
            "ログビューアを開く",
            lx + 150,
            y - 2,
            130,
            IDC_OPEN_LOG,
        );
        y += STEP;
        label(h, inst, "オーバーレイテーマ", lx, y + 2, 130);
        combo(h, inst, lx + 140, y, 130, IDC_OVERLAY_THEME);
        y += STEP;
        button(
            h,
            inst,
            "外部送信同意をリセット",
            lx,
            y,
            184,
            IDC_CONSENT_RESET,
        );
        button(
            h,
            inst,
            "設定をリセット (再起動)",
            lx + 192,
            y,
            184,
            IDC_RESET_SETTINGS,
        );
    }

    // ---- 中列 グループ3: OCR設定 (旧 2. OCR設定) ----
    {
        let gx = col_x[1];
        let lx = inner(gx);
        let cx = gx + 152;
        group(h, inst, "3. OCR設定", gx, GROUP3_Y, COL_W, GROUP3_H);
        let mut y = GROUP3_Y + GTOP;
        label(h, inst, "既定OCRエンジン", lx, y + 2, 130);
        combo(h, inst, cx, y, 170, IDC_OCR);
        y += STEP;
        ctl(
            h,
            inst,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            lx,
            y,
            COL_W - 24,
            40,
            IDC_OCR_EXP,
        ); // 解説表示
        y += 44;
        label(h, inst, "OneOCR", lx, y + 2, 130);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "確認中…",
            WINDOW_STYLE(0),
            cx,
            y + 2,
            140,
            20,
            IDC_ONEOCR_STATUS,
        );
        y += STEP;
        label(h, inst, "PaddleOCR", lx, y + 2, 130);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "確認中…",
            WINDOW_STYLE(0),
            cx,
            y + 2,
            100,
            20,
            IDC_PADDLE_STATUS,
        );
        // 「取得ページ」ボタンと位置・幅を揃える(cx+key_w+6, 76px)
        button(
            h,
            inst,
            "インストール",
            cx + key_w + 6,
            y - 2,
            76,
            IDC_PADDLE_INSTALL,
        );
        y += STEP;
        // TeamViewer/RDP等でOCRを優先させたいアプリと、認識自体を行わないアプリの
        // 2つの一覧を管理する (SPECv0.5.5 §2)
        button(
            h,
            inst,
            "アプリ別の動作設定...",
            lx,
            y,
            220,
            IDC_OCR_PRIORITY_APPS,
        );
    }

    // ---- 中列 グループ4: 翻訳設定 (旧 3. 翻訳設定) ----
    {
        let gx = col_x[1];
        let lx = inner(gx);
        let cx = gx + 152;
        group(h, inst, "4. 翻訳設定", gx, GROUP4_Y, COL_W, GROUP4_H);
        let mut y = GROUP4_Y + GTOP;
        label(h, inst, "既定翻訳エンジン", lx, y + 2, 130);
        combo(h, inst, cx, y, 170, IDC_TR);
        y += STEP;
        // 解説表示: OCR設定側と同じ高さ(40px)に揃える (旧60pxは1行分の余白が無駄だった)
        ctl(
            h,
            inst,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            lx,
            y,
            COL_W - 24,
            40,
            IDC_TR_EXP,
        );
        y += 44;
        label(h, inst, "ローカルONNX翻訳 (FuguMT)", lx, y + 2, 150);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "確認中…",
            WINDOW_STYLE(0),
            cx,
            y + 2,
            100,
            20,
            IDC_ONNX_STATUS,
        );
        // 「取得ページ」ボタンと位置・幅を揃える(cx+key_w+6, 76px)
        button(
            h,
            inst,
            "インストール",
            cx + key_w + 6,
            y - 2,
            76,
            IDC_ONNX_INSTALL,
        );
        y += STEP;
        label(h, inst, "翻訳元言語 / 訳先言語", lx, y + 2, 140);
        combo(h, inst, cx, y, 70, IDC_SRCLANG);
        label(h, inst, "→", cx + 76, y + 2, 16);
        combo(h, inst, cx + 94, y, 70, IDC_LANG);
        y += STEP;
        label(h, inst, "DeepL APIキー", lx, y + 2, 130);
        password_edit(h, inst, cx, y, key_w, IDC_DEEPL);
        button(
            h,
            inst,
            "取得ページ",
            cx + key_w + 6,
            y - 2,
            76,
            IDC_DEEPL_URL,
        );
        y += STEP;
        label(h, inst, "Google Trans APIキー", lx, y + 2, 140);
        password_edit(h, inst, cx, y, key_w, IDC_GOOGLE);
        button(
            h,
            inst,
            "取得ページ",
            cx + key_w + 6,
            y - 2,
            76,
            IDC_GOOGLE_URL,
        );
    }

    // ---- 右列 グループ5: LLMプロファイル設定 ----
    {
        let gx = col_x[2];
        let lx = inner(gx);
        let cx = gx + 100;
        group(
            h,
            inst,
            "5. LLMプロファイル設定",
            gx,
            GROUP5_Y,
            COL_W,
            GROUP5_H,
        );
        // グループ6と同じ操作ボタン列(bx=lx+286, 幅96)をこのグループでも使い、
        // 縦に隣接する2グループでボタンの並びが揃って見えるようにする (SPECv0.5.5)。
        const ACTION_BX: i32 = 286; // lxからの相対オフセット (グループ6のbxと同一値)
        const ACTION_BTN_W: i32 = 96; // グループ6のBTN_Wと同一値
        let mut y = GROUP5_Y + GTOP;
        label(h, inst, "プロファイル編集", lx, y + 2, 90);
        combo(h, inst, lx + 96, y, 150, IDC_PROF_LIST);
        button(
            h,
            inst,
            "既定にする",
            lx + ACTION_BX,
            y,
            ACTION_BTN_W,
            IDC_PROF_SET_DEFAULT,
        );
        y += STEP;
        // 「プロファイル編集」コンボと同じX(lx+96)から始める
        button(h, inst, "新規", lx + 96, y, 46, IDC_PROF_NEW);
        button(h, inst, "複製", lx + 96 + 50, y, 60, IDC_PROF_DUP);
        button(h, inst, "削除", lx + 96 + 114, y, 46, IDC_PROF_DEL);
        y += STEP;
        label(h, inst, "API登録名", lx, y + 2, 84);
        edit(h, inst, cx, y, 140, IDC_PROF_NAME);
        label(h, inst, "種別", cx + 150, y + 2, 36);
        // 種別名(「GitHub Models」等)が閉じた表示幅より長いため、ドロップダウン一覧の幅だけ広げる
        combo_set_dropped_width(combo(h, inst, cx + 188, y, 100, IDC_PROF_TYPE), 160);
        y += STEP;
        label(h, inst, "接続先 / CLI", lx, y + 2, 84);
        edit(h, inst, cx, y, 288, IDC_PROF_URL);
        y += STEP;
        label(h, inst, "APIキー/認証", lx, y + 2, 84);
        // 「モデル名」の入力欄と幅を揃える
        password_edit(h, inst, cx, y, 174, IDC_PROF_KEY);
        // 「種別」コンボ・「解説プロンプト」ボタンと右端(cx+288)を揃える
        button(
            h,
            inst,
            "キーを入手",
            cx + 288 - 84,
            y - 2,
            84,
            IDC_PROF_KEY_URL,
        );
        y += STEP;
        label(h, inst, "モデル名", lx, y + 2, 84);
        combo_set_dropped_width(editable_combo(h, inst, cx, y, 174, IDC_PROF_MODEL), 330);
        // 応答の最大トークン数 (SPECv0.5.3: 長い解説が途中で切れる場合に引き上げる)
        label(h, inst, "最大Token", cx + 180, y + 2, 60);
        edit(h, inst, cx + 240, y, 48, IDC_PROF_MAXTOK);
        y += STEP;
        // 疎通確認 (SPECv0.5.5): Ollama/LM Studio等ローカルサーバでモデル名が分からない場合に
        // 使う。成功時、モデル名欄が空欄ならAPIが返した先頭のモデルidを自動入力する。
        // ボタンのXは「解説プロンプト」と揃え、状態表示はその左側に置く。
        ctl(
            h,
            inst,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            cx,
            y + 2,
            190,
            20,
            IDC_PROF_CONN_STATUS,
        );
        button(
            h,
            inst,
            "モデル取得",
            cx + 196,
            y - 2,
            90,
            IDC_PROF_TEST_CONN,
        );
        y += STEP;
        // プロンプトは専用の編集ウィンドウで編集する (SPECv0.4.7 §1)
        label(h, inst, "プロンプト編集", lx, y + 4, 84);
        button(h, inst, "翻訳プロンプト", cx, y, 92, IDC_PROMPT_TR_BTN);
        button(h, inst, "OCRプロンプト", cx + 98, y, 92, IDC_PROMPT_OCR_BTN);
        button(
            h,
            inst,
            "解説プロンプト",
            cx + 196,
            y,
            92,
            IDC_PROMPT_EXP_BTN,
        );
    }

    // ---- 右列 グループ6: ローカルLLM (llama.cpp) (SPECv0.5.2追補) ----
    // ラベル/状態表示/操作ボタンの3列を全行で同じX位置・同じ幅に揃える。
    // パス欄+参照ボタンの行も、参照ボタンが他行のボタン列(BX)に揃うよう幅を合わせる。
    {
        let gx = col_x[2];
        let lx = inner(gx);
        const LABEL_W: i32 = 150;
        let vx = lx + LABEL_W + 8; // 状態表示・値入力の開始X
        const VALUE_W: i32 = 120;
        let bx = vx + VALUE_W + 8; // 操作ボタンの開始X (全行共通)
        const BTN_W: i32 = 96;
        let path_w = bx - lx - 8; // パス欄の幅 (参照ボタンがbxに揃うよう逆算)
        group(
            h,
            inst,
            "6. ローカルLLMサーバー (llama.cpp)",
            gx,
            GROUP6_Y,
            COL_W,
            GROUP6_H,
        );
        let mut y = GROUP6_Y + GTOP;
        label(h, inst, "サーバープログラム本体", lx, y + 2, LABEL_W);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "確認中…",
            WINDOW_STYLE(0),
            vx,
            y + 2,
            VALUE_W,
            20,
            IDC_LLAMA_BIN_STATUS,
        );
        button(
            h,
            inst,
            "インストール",
            bx,
            y - 2,
            BTN_W,
            IDC_LLAMA_BIN_INSTALL,
        );
        y += STEP;
        // 導入済みのビルド種別(CPU/CUDA/Radeon)の表示と、停止して削除するボタン (SPECv0.5.5)
        label(h, inst, "導入済みビルド", lx, y + 2, LABEL_W);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "-",
            WINDOW_STYLE(0),
            vx,
            y + 2,
            VALUE_W,
            20,
            IDC_LLAMA_VARIANT_STATUS,
        );
        button(h, inst, "削除", bx, y - 2, BTN_W, IDC_LLAMA_BIN_DELETE);
        y += STEP;
        // モデルファイルは既定パス(自動ダウンロード)またはLM Studio等で導入済みのGGUFの
        // 明示パスのどちらかを使う。空欄なら既定パスを使う (llama_install::resolve_model_path)。
        label(h, inst, "言語モデル(Gemma4-E2B)", lx, y + 2, LABEL_W);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "確認中…",
            WINDOW_STYLE(0),
            vx,
            y + 2,
            VALUE_W,
            20,
            IDC_LLAMA_MODEL_STATUS,
        );
        button(
            h,
            inst,
            "ダウンロード",
            bx,
            y - 2,
            BTN_W,
            IDC_LLAMA_MODEL_INSTALL,
        );
        y += STEP;
        edit(h, inst, lx, y, path_w, IDC_LLAMA_MODEL_PATH);
        button(h, inst, "参照…", bx, y - 2, BTN_W, IDC_LLAMA_MODEL_BROWSE);
        y += STEP;
        // mmproj(画像入力対応): 指定されていればサーバー起動時に --mmproj で渡され、
        // 同一ポートのまま画像入力(OCRのLLM経路)にも対応する。未指定ならテキスト専用。
        label(h, inst, "画像入力モデル(mmproj)", lx, y + 2, LABEL_W);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "確認中…",
            WINDOW_STYLE(0),
            vx,
            y + 2,
            VALUE_W,
            20,
            IDC_LLAMA_MMPROJ_STATUS,
        );
        button(
            h,
            inst,
            "ダウンロード",
            bx,
            y - 2,
            BTN_W,
            IDC_LLAMA_MMPROJ_INSTALL,
        );
        y += STEP;
        edit(h, inst, lx, y, path_w, IDC_LLAMA_MMPROJ_PATH);
        button(h, inst, "参照…", bx, y - 2, BTN_W, IDC_LLAMA_MMPROJ_BROWSE);
        y += STEP;
        label(h, inst, "サーバーポート", lx, y + 2, LABEL_W);
        edit(h, inst, vx, y, 70, IDC_LLAMA_PORT);
        y += STEP;
        label(h, inst, "サーバー状態", lx, y + 2, LABEL_W);
        ctl(
            h,
            inst,
            w!("STATIC"),
            "停止中",
            WINDOW_STYLE(0),
            vx,
            y + 2,
            VALUE_W,
            20,
            IDC_LLAMA_SERVER_STATUS,
        );
        button(h, inst, "起動", bx, y - 2, BTN_W, IDC_LLAMA_TOGGLE);
        y += STEP;
        checkbox(
            h,
            inst,
            "起動時にサーバーを自動起動する",
            lx,
            y,
            260,
            IDC_LLAMA_AUTOSTART,
        );
    }

    // ---- 下部ボタン領域 (右下; SPECv0.4 §5.2)
    // 設定は変更時に即座に保存されるため【閉じる】のみ (SPECv0.4.7 改)
    let right = col_x[2] + COL_W;
    button(h, inst, "閉じる", right - 86, LAYOUT_BTN_Y, 80, IDC_CLOSE);

    // ---- 左下欄外: バージョン情報 (SPECv0.5.2追補。開発者名を併記: SPECv0.5.4 §17) ----
    let version_text = version_info_text(Config::load().boss_guard);
    ctl(
        h,
        inst,
        w!("STATIC"),
        &version_text,
        WINDOW_STYLE(0),
        col_x[0],
        LAYOUT_BTN_Y + 4,
        480,
        20,
        IDC_VERSION_INFO,
    );
    button(
        h,
        inst,
        "使い方",
        col_x[0] + 486,
        LAYOUT_BTN_Y,
        80,
        IDC_GITHUB_LINK,
    );
    button(
        h,
        inst,
        "更新を確認",
        col_x[0] + 572,
        LAYOUT_BTN_Y,
        90,
        IDC_CHECK_UPDATE,
    );

    // フォント設定
    unsafe {
        let font: HFONT = make_font(13, false);
        FONT.with(|f| *f.borrow_mut() = font.0 as isize);
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumChildWindows(
            Some(h),
            Some(set_font_proc),
            LPARAM(font.0 as isize),
        );
    }
}

fn version_info_text(boss_guard: bool) -> String {
    let developer = if boss_guard {
        crate::util::HIDDEN_BRANDING
    } else {
        APP_DEVELOPER
    };
    format!(
        "{}  v{}  (更新日: {APP_UPDATE_DATE})  開発: {developer}",
        crate::util::app_display_name(boss_guard),
        env!("CARGO_PKG_VERSION")
    )
}

fn apply_boss_guard(h: HWND, enabled: bool) {
    let title = to_wide(&crate::window_title::WindowTitle::create_with_branding(
        "設定", enabled,
    ));
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(title.as_ptr()));
    }
    set_ctl_text(h, IDC_VERSION_INFO, &version_info_text(enabled));
}

fn second_key_options(first: &str) -> Vec<&'static str> {
    KEY_OPTIONS
        .iter()
        .copied()
        // 「なし」は常に残す。左が無印修飾キーなら、右から同系統の無印・L・Rを除外する。
        .filter(|candidate| !second_key_excluded(first, candidate))
        .collect()
}

fn second_key_excluded(first: &str, candidate: &str) -> bool {
    if candidate == "なし" || first == "なし" {
        return false;
    }
    match first {
        "Ctrl" => matches!(candidate, "Ctrl" | "LCtrl" | "RCtrl"),
        "Shift" => matches!(candidate, "Shift" | "LShift" | "RShift"),
        "Alt" => matches!(candidate, "Alt" | "LAlt" | "RAlt"),
        "Win" => matches!(candidate, "Win" | "LWin" | "RWin"),
        _ => candidate == first,
    }
}

fn normalized_second_key<'a>(first: &str, second: &'a str) -> &'a str {
    if second_key_excluded(first, second) {
        "なし"
    } else {
        second
    }
}

fn populate_key_pair(h: HWND, first_id: i32, second_id: i32, first: &str, second: &str) {
    let first = if KEY_OPTIONS.contains(&first) {
        first
    } else {
        "なし"
    };
    let second = normalized_second_key(first, second);
    let second_options = second_key_options(first);

    combo_reset(h, first_id);
    combo_fill(
        h,
        first_id,
        &KEY_OPTIONS,
        KEY_OPTIONS
            .iter()
            .position(|candidate| *candidate == first)
            .unwrap_or(0),
    );
    combo_reset(h, second_id);
    combo_fill(
        h,
        second_id,
        &second_options,
        second_options
            .iter()
            .position(|candidate| *candidate == second)
            .unwrap_or(0),
    );
}

fn selected_key(h: HWND, id: i32) -> String {
    let cb = get_dlg_item(h, id);
    let selected = combo_get_item_text(cb, combo_sel(h, id));
    if KEY_OPTIONS.contains(&selected.as_str()) {
        selected
    } else {
        "なし".to_string()
    }
}

fn populate_key_combos(h: HWND, cfg: &Config) {
    // 設定画面を再利用した場合も候補を入れ直し、第2欄から第1欄の実キーを除外する。
    populate_key_pair(h, IDC_HOLDKEY, IDC_HOLDKEY2, &cfg.hold_key, &cfg.hold_key2);
    populate_key_pair(
        h,
        IDC_DETECT_KEY,
        IDC_DETECT_KEY2,
        &cfg.detect_key,
        &cfg.detect_key2,
    );
    update_key_conflict_label(h);
}

fn populate(h: HWND) {
    let cfg = Config::load();
    let text_key_index = TEXT_CAPTURE_KEYS
        .iter()
        .position(|key| *key == cfg.text_capture_key)
        .unwrap_or(TEXT_CAPTURE_KEYS.len() - 1);
    combo_fill(h, IDC_TEXT_CAPTURE_KEY, &TEXT_CAPTURE_KEYS, text_key_index);
    set_ctl_text(h, IDC_INSTANT_TEXT, &cfg.instant_text_shortcut);
    set_ctl_text(h, IDC_INSTANT_IMAGE, &cfg.instant_image_shortcut);
    set_ctl_text(h, IDC_HOTKEY, &cfg.region_hotkey);
    populate_key_combos(h, &cfg);
    set_ctl_text(h, IDC_POLL, &cfg.poll_ms.to_string());
    set_ctl_text(h, IDC_PIN_HOLD, &cfg.pin_hold_seconds.to_string());
    combo_fill(
        h,
        IDC_OCR,
        &OCR_DISP,
        OCR_KEYS
            .iter()
            .position(|k| *k == cfg.default_ocr)
            .unwrap_or(0),
    );
    combo_fill(
        h,
        IDC_TR,
        &TR_DISP,
        TR_KEYS
            .iter()
            .position(|k| *k == cfg.default_translator)
            .unwrap_or(0),
    );
    combo_fill(
        h,
        IDC_SRCLANG,
        &LANGS,
        LANGS
            .iter()
            .position(|k| *k == cfg.source_lang)
            .unwrap_or(1),
    );
    combo_fill(
        h,
        IDC_LANG,
        &LANGS,
        LANGS
            .iter()
            .position(|k| *k == cfg.target_lang)
            .unwrap_or(0),
    );
    set_ctl_text(h, IDC_DEEPL, &cfg.deepl_key());
    set_ctl_text(h, IDC_GOOGLE, &cfg.google_key());

    PROFILES.with(|p| *p.borrow_mut() = cfg.api_profiles.clone());
    // 既定LLMプロファイル名を保持する (active とは独立)。コンボの「(既定)」表示に使うため
    // refill_profile_combo より先に確定させておく。
    let default_name = if cfg
        .api_profiles
        .iter()
        .any(|p| p.name == cfg.default_api_profile)
    {
        cfg.default_api_profile.clone()
    } else {
        cfg.api_profiles
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_default()
    };
    DEFAULT_PROFILE.with(|d| *d.borrow_mut() = default_name);
    let sel = cfg
        .api_profiles
        .iter()
        .position(|p| p.name == cfg.active_api_profile)
        .unwrap_or(0);
    refill_profile_combo(h, sel);

    combo_reset(h, IDC_PROF_TYPE);
    combo_fill(h, IDC_PROF_TYPE, &API_TYPE_DISP, 0);

    load_profile_to_ui(h, sel);
    update_prof_default_btn(h);
    check_set(h, IDC_AUTOSTART, cfg.autostart);
    check_set(h, IDC_BOSS_GUARD, cfg.boss_guard);
    check_set(h, IDC_PERFLOG, cfg.perf_log);
    check_set(h, IDC_LOG_ENABLED, cfg.log_enabled);
    check_set(h, IDC_DEBUG_MODE, cfg.debug_mode);
    check_set(
        h,
        IDC_SEND_FULL_SCREENSHOT_TO_LLM,
        cfg.send_full_screenshot_to_llm,
    );
    check_set(h, IDC_DETECT_MODE, cfg.detect_enabled);
    check_set(h, IDC_PREVIEW_DETECT_MODE, cfg.preview_detect_enabled);
    combo_fill(
        h,
        IDC_OVERLAY_THEME,
        &THEME_DISP,
        THEME_KEYS
            .iter()
            .position(|k| *k == cfg.overlay_theme)
            .unwrap_or(0),
    );
    set_ctl_text(h, IDC_LOG_MAX, &cfg.log_max_records.to_string());
    set_ctl_text(h, IDC_LLAMA_PORT, &cfg.llama_port.to_string());
    set_ctl_text(h, IDC_LLAMA_MODEL_PATH, &cfg.llama_model_path);
    check_set(h, IDC_LLAMA_AUTOSTART, cfg.llama_auto_start);
    set_ctl_text(h, IDC_LLAMA_MMPROJ_PATH, &cfg.llama_mmproj_path);
    refresh_oneocr_status(h);
    refresh_paddle_status(h);
    refresh_onnx_status(h);
    refresh_llama_status(h);
    update_explanations(h);
}

/// OneOCRがこのPCで使用可能かの判定結果 (config::engine_available("oneocr") と同じ判定) を表示する。
/// PaddleOCRと異なり利用者が能動的に導入する手段が無い (Snipping Toolからの検出/自動コピー) ため、
/// インストールボタンは設けず判定結果のみ示す。
fn refresh_oneocr_status(h: HWND) {
    let available = crate::oneocr::available();
    set_ctl_text(
        h,
        IDC_ONEOCR_STATUS,
        if available {
            "利用可能です"
        } else {
            "利用できません"
        },
    );
}

/// PaddleOCRの導入状況をステータス欄・ボタンに反映する
fn refresh_paddle_status(h: HWND) {
    let installed = crate::paddle_install::installed();
    set_ctl_text(
        h,
        IDC_PADDLE_STATUS,
        if installed {
            "導入済み"
        } else {
            "未導入"
        },
    );
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_PADDLE_INSTALL)
                .unwrap_or_default(),
            !installed,
        );
    }
}

/// 設定画面で現在選択中のローカル翻訳モデル種別
/// ローカルONNX翻訳モデル(FuguMT)の導入状況をステータス欄・ボタンに反映する
fn refresh_onnx_status(h: HWND) {
    let installed = crate::onnx_translate_install::installed();
    set_ctl_text(
        h,
        IDC_ONNX_STATUS,
        if installed {
            "導入済み"
        } else {
            "未導入"
        },
    );
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_ONNX_INSTALL)
                .unwrap_or_default(),
            !installed,
        );
    }
}

/// llama.cpp本体・モデルの両方が導入済みになったら、"LocalLLM" という名前のAPIプロファイルが
/// 無ければ自動登録する (SPECv0.5.2追補)。既に存在する場合は利用者の編集を尊重し上書きしない。
fn ensure_local_llm_profile_if_ready(h: HWND) {
    if !(crate::llama_install::installed() && crate::llama_install::model_installed()) {
        return;
    }
    let mut cfg = Config::load();
    if cfg.api_profiles.iter().any(|p| p.name == "LocalLLM") {
        return;
    }
    let port: u32 = get_ctl_text(h, IDC_LLAMA_PORT)
        .trim()
        .parse()
        .unwrap_or(crate::llama_server::DEFAULT_PORT);
    let profile = crate::config::ApiProfile {
        name: "LocalLLM".into(),
        api_type: crate::config::ApiType::LlamaCpp,
        model_name: crate::config::ApiType::LlamaCpp.default_model().into(),
        api_url: format!("http://localhost:{port}/v1/chat/completions"),
        api_key_enc: String::new(),
        cli_path: String::new(),
        ocr_prompt: crate::config::DEFAULT_GEMINI_OCR_PROMPT.into(),
        translate_prompt: crate::config::DEFAULT_GEMINI_TRANSLATE_PROMPT.into(),
        explain_prompt: crate::config::DEFAULT_GEMINI_EXPLAIN_PROMPT.into(),
        max_tokens: crate::config::DEFAULT_MAX_TOKENS,
    };
    cfg.api_profiles.push(profile.clone());
    cfg.save();
    PROFILES.with(|p| p.borrow_mut().push(profile));
    let sel = PROFILES.with(|p| p.borrow().len().saturating_sub(1));
    refill_profile_combo(h, sel);
}

/// llama.cppのサーバーポート変更を、既存プロファイルのURLへも反映する (SPECv0.5.5)。
/// api_type が LlamaCpp で、かつURLが「旧ポートでの既定形式」のままのプロファイルだけを
/// 更新する — ユーザーが手動で別サーバのURLへ書き換えている場合はその編集を尊重し触らない。
fn update_llama_profile_urls_for_port(old_port: u32, new_port: u32) {
    if old_port == new_port {
        return;
    }
    let old_url = format!("http://localhost:{old_port}/v1/chat/completions");
    let new_url = format!("http://localhost:{new_port}/v1/chat/completions");
    PROFILES.with(|p| {
        for prof in p.borrow_mut().iter_mut() {
            if prof.api_type == crate::config::ApiType::LlamaCpp && prof.api_url == old_url {
                prof.api_url = new_url.clone();
            }
        }
    });
}

/// llama.cpp本体・モデルの導入状況とサーバー稼働状況をステータス欄・ボタンに反映する
/// (SPECv0.5.2追補)。稼働確認はポートへの疎通確認のため、未導入時はスキップする。
fn refresh_llama_status(h: HWND) {
    let bin_ok = crate::llama_install::installed();
    let override_path = get_ctl_text(h, IDC_LLAMA_MODEL_PATH);
    let model_path = crate::llama_install::resolve_model_path(&override_path);
    let model_ok = model_path.is_file();
    // バージョン情報が取れれば「{tag} 導入済み」、無ければ(v0.5.4以前の導入等)従来通り
    // 「導入済み」にフォールバックする (SPECv0.5.5)。
    let bin_status = if bin_ok {
        match crate::llama_install::installed_version() {
            Some((tag, _)) if !tag.is_empty() => format!("{tag} 導入済み"),
            _ => "導入済み".to_string(),
        }
    } else {
        "未導入".to_string()
    };
    set_ctl_text(h, IDC_LLAMA_BIN_STATUS, &bin_status);
    set_ctl_text(
        h,
        IDC_LLAMA_MODEL_STATUS,
        if model_ok {
            "選択済み"
        } else {
            "未選択"
        },
    );
    // 本体ボタンは導入済みでもグレーアウトせず、「更新を確認」に切り替えて常に押せる
    // ようにする (SPECv0.5.5: 新しいバージョンが出たときに更新できるようにするため)。
    set_ctl_text(
        h,
        IDC_LLAMA_BIN_INSTALL,
        if bin_ok {
            "更新を確認"
        } else {
            "インストール"
        },
    );
    // 導入済みビルド種別の表示と削除ボタンの有効/無効 (SPECv0.5.5)
    let variant_label = if bin_ok {
        crate::llama_install::installed_variant()
            .map(|v| v.label())
            .unwrap_or("不明(旧バージョン)")
    } else {
        "-"
    };
    set_ctl_text(h, IDC_LLAMA_VARIANT_STATUS, variant_label);
    // ダウンロードボタンは既定の管理下ディレクトリに既にモデルがあれば無効化する
    // (SPECv0.5.2追補: 参照ボタンで指定した外部パスの有無は問わない。あくまで
    // 「このボタンでダウンロードした結果」の有無で判定する)。
    let downloaded = crate::llama_install::model_installed();
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_BIN_INSTALL)
                .unwrap_or_default(),
            true,
        );
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_BIN_DELETE)
                .unwrap_or_default(),
            bin_ok,
        );
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_MODEL_INSTALL)
                .unwrap_or_default(),
            !downloaded,
        );
    }
    // mmproj(画像入力対応)の状態: 任意項目のため、未選択でもサーバーはテキスト専用として起動できる
    let mmproj_path =
        crate::llama_install::resolve_mmproj_path(&get_ctl_text(h, IDC_LLAMA_MMPROJ_PATH));
    let mmproj_ok = mmproj_path.is_file();
    set_ctl_text(
        h,
        IDC_LLAMA_MMPROJ_STATUS,
        if mmproj_ok {
            "選択済み"
        } else {
            "未選択(任意)"
        },
    );
    let mmproj_downloaded = crate::llama_install::mmproj_installed();
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_MMPROJ_INSTALL)
                .unwrap_or_default(),
            !mmproj_downloaded,
        );
    }

    let port: u32 = get_ctl_text(h, IDC_LLAMA_PORT)
        .trim()
        .parse()
        .unwrap_or(crate::llama_server::DEFAULT_PORT);
    let running = bin_ok && model_ok && crate::llama_server::is_running(port);
    set_ctl_text(
        h,
        IDC_LLAMA_SERVER_STATUS,
        if running { "稼働中" } else { "停止中" },
    );
    set_ctl_text(h, IDC_LLAMA_TOGGLE, if running { "停止" } else { "起動" });
    // 起動ボタンは常に押せる状態にしておく。本体/モデル未導入で起動できない場合は
    // llama_server::start() が理由付きのエラーメッセージを返すので、そちらで案内する
    // (SPECv0.5.2追補: 押せない理由が分からずグレーアウトだけ見える状態を避ける)。
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_TOGGLE)
                .unwrap_or_default(),
            true,
        );
    }
}

/// 選択されたOCRエンジンおよび翻訳エンジンに対する解説をStatic Textに反映する
fn update_explanations(h: HWND) {
    let ocr_idx = combo_sel(h, IDC_OCR).min(OCR_KEYS.len().saturating_sub(1));
    let ocr_desc = if OCR_KEYS.is_empty() {
        ""
    } else {
        match OCR_KEYS[ocr_idx] {
            "oneocr" => {
                "【OneOCR】Windows11標準モデルを使用する、軽量・高速で標準的なOCRエンジンです。"
            }
            "win" => {
                "【Windows】内蔵OCR(MediaOCR)を使用します。Windows10対応ですが精度は劣ります。"
            }
            "paddle" => "【PaddleOCR】高精度なOCRです。インストールが必要です。",
            "llm" => "【LLM】AIを使用して画像から直接テキストを抽出します。",
            _ => "",
        }
    };
    set_ctl_text(h, IDC_OCR_EXP, ocr_desc);

    let tr_idx = combo_sel(h, IDC_TR).min(TR_KEYS.len().saturating_sub(1));
    let tr_desc = if TR_KEYS.is_empty() {
        ""
    } else {
        match TR_KEYS[tr_idx] {
            "local" => "【ローカルONNX】オフラインで高速・安全に翻訳します。",
            "deepl" => "【DeepL】高精度な翻訳を行います。APIキーが必要です。",
            "google" => "【Google】Google翻訳を使用します。APIキーが必要です。",
            "llm" => "【LLM】AIプロファイルを使用して文脈に応じた翻訳を行います。",
            _ => "",
        }
    };
    set_ctl_text(h, IDC_TR_EXP, tr_desc);
}

/// APIプロファイル種別のコンボ表示順 (IDC_PROF_TYPE の選択indexと対応)
const API_TYPE_ORDER: [crate::config::ApiType; 15] = [
    crate::config::ApiType::Gemini,
    crate::config::ApiType::OpenAI,
    crate::config::ApiType::Claude,
    crate::config::ApiType::LlamaCpp,
    crate::config::ApiType::HuggingFace,
    crate::config::ApiType::OpenRouter,
    crate::config::ApiType::GitHubModels,
    crate::config::ApiType::NvidiaNim,
    crate::config::ApiType::Ollama,
    crate::config::ApiType::LmStudio,
    crate::config::ApiType::CodexCli,
    crate::config::ApiType::ClaudeCli,
    crate::config::ApiType::CopilotCli,
    crate::config::ApiType::GeminiCli,
    crate::config::ApiType::KimiCli,
];
const API_TYPE_DISP: [&str; 15] = [
    "Gemini",
    "OpenAI",
    "Claude",
    "llama.cpp",
    "Hugging Face",
    "OpenRouter",
    "GitHub Models",
    "NVIDIA NIM",
    "Ollama",
    "LM Studio",
    "Codex CLI",
    "Claude CLI",
    "GitHub Copilot CLI",
    "Gemini CLI",
    "Kimi Code CLI",
];

fn api_type_index(t: &crate::config::ApiType) -> usize {
    API_TYPE_ORDER.iter().position(|x| x == t).unwrap_or(0)
}

/// コンボの内容を全消去する
/// PROFILES の内容でプロファイル一覧コンボを再構築する。既定LLMプロファイルには
/// 末尾に「(既定)」を併記する (表示のみ。名前そのものやconfig.jsonには付与しない)。
fn refill_profile_combo(h: HWND, sel: usize) {
    let default_name = DEFAULT_PROFILE.with(|d| d.borrow().clone());
    let names: Vec<String> = PROFILES.with(|p| {
        p.borrow()
            .iter()
            .map(|x| {
                if x.name == default_name {
                    format!("{} (既定)", x.name)
                } else {
                    x.name.clone()
                }
            })
            .collect()
    });
    let strs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();

    combo_reset(h, IDC_PROF_LIST);
    combo_fill(h, IDC_PROF_LIST, &strs, sel);
}

/// 【既定にする】ボタンの有効/無効を更新する。選択中が既に既定なら無効。
fn update_prof_default_btn(h: HWND) {
    let sel = combo_sel(h, IDC_PROF_LIST);
    let is_current_default = PROFILES.with(|p| {
        let default_name = DEFAULT_PROFILE.with(|d| d.borrow().clone());
        p.borrow()
            .get(sel)
            .map(|x| x.name == default_name)
            .unwrap_or(false)
    });
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_PROF_SET_DEFAULT)
                .unwrap_or_default(),
            !is_current_default,
        );
    }
}

fn load_profile_to_ui(h: HWND, idx: usize) {
    PROFILES.with(|p| {
        let profiles = p.borrow();
        if let Some(prof) = profiles.get(idx) {
            set_ctl_text(h, IDC_PROF_NAME, &prof.name);
            combo_select(h, IDC_PROF_TYPE, api_type_index(&prof.api_type));
            refill_model_combo(h, &prof.api_type, &[], &prof.model_name);
            set_ctl_text(
                h,
                IDC_PROF_URL,
                if prof.api_type.is_cli() {
                    &prof.cli_path
                } else {
                    &prof.api_url
                },
            );
            set_ctl_text(h, IDC_PROF_KEY, &prof.get_key());
            set_ctl_text(h, IDC_PROF_MAXTOK, &prof.max_tokens.to_string());
            update_profile_kind_controls(h, &prof.api_type);
        }
    });
}

/// モデル候補を更新する。現在の自由入力値は候補に存在しなくても保持する。
fn refill_model_combo(
    h: HWND,
    api_type: &crate::config::ApiType,
    discovered: &[String],
    current: &str,
) {
    let mut models = if discovered.is_empty() && api_type.is_cli() {
        crate::llm_cli::fallback_models(api_type)
    } else {
        discovered.to_vec()
    };
    let default = api_type.default_model();
    if !default.is_empty() && !models.iter().any(|m| m.eq_ignore_ascii_case(default)) {
        models.insert(0, default.to_string());
    }
    if !current.trim().is_empty()
        && !models
            .iter()
            .any(|m| m.eq_ignore_ascii_case(current.trim()))
    {
        models.push(current.trim().to_string());
    }
    let mut seen = std::collections::HashSet::new();
    models.retain(|model| seen.insert(model.to_ascii_lowercase()));
    combo_reset(h, IDC_PROF_MODEL);
    let refs: Vec<&str> = models.iter().map(String::as_str).collect();
    combo_fill(h, IDC_PROF_MODEL, &refs, 0);
    set_ctl_text(
        h,
        IDC_PROF_MODEL,
        if current.trim().is_empty() {
            default
        } else {
            current.trim()
        },
    );
}

/// API種別ではURL/キー、CLI種別では実行ファイル/外部ログインを使うため入力欄の意味と
/// 有効状態を切り替える。接続先欄は共用し、CLI時は空欄ならPATH自動検出とする。
fn update_profile_kind_controls(h: HWND, api_type: &crate::config::ApiType) {
    let is_cli = api_type.is_cli();
    let uses_api_key = !is_cli
        && !matches!(
            api_type,
            crate::config::ApiType::LlamaCpp
                | crate::config::ApiType::Ollama
                | crate::config::ApiType::LmStudio
        );
    unsafe {
        for (id, enabled) in [
            (IDC_PROF_KEY, uses_api_key),
            (IDC_PROF_MAXTOK, !is_cli),
            (IDC_PROF_KEY_URL, !api_type.key_url().is_empty()),
        ] {
            let _ = EnableWindow(
                windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), id)
                    .unwrap_or_default(),
                enabled,
            );
        }
    }
    set_ctl_text(
        h,
        IDC_PROF_KEY_URL,
        if is_cli {
            "導入案内"
        } else {
            "キーを入手"
        },
    );
    if is_cli {
        let status = PROFILES.with(|p| {
            let sel = combo_sel(h, IDC_PROF_LIST);
            p.borrow()
                .get(sel)
                .and_then(|prof| crate::llm_cli::resolve_executable(prof).ok())
                .map(|path| {
                    format!(
                        "検出済み: {}",
                        path.file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy()
                    )
                })
                .unwrap_or_else(|| "CLI未検出".into())
        });
        set_ctl_text(h, IDC_PROF_CONN_STATUS, &status);
    } else {
        set_ctl_text(h, IDC_PROF_CONN_STATUS, "");
    }
}

/// GGUFファイル選択ダイアログを開く (SPECv0.5.2追補: LM Studio等で導入済みのモデルを
/// 再利用する場合に使う)。キャンセル時は None。
fn browse_gguf_file(h: HWND, path_ctl_id: i32) -> Option<String> {
    let mut file_buf = [0u16; 1024];
    // 既存の入力値を初期値として使う (ユーザーが既に手入力していた場合の起点)
    let current = get_ctl_text(h, path_ctl_id);
    if !current.trim().is_empty() {
        let wide = to_wide(current.trim());
        let n = wide.len().min(file_buf.len() - 1);
        file_buf[..n].copy_from_slice(&wide[..n]);
    }
    let filter = to_wide("GGUFモデル (*.gguf)\0*.gguf\0すべてのファイル (*.*)\0*.*\0\0");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if !ok.as_bool() {
        return None;
    }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&file_buf[..len]))
}

/// インストールボタン押下時の共通処理: ボタン無効化→バックグラウンドDL→完了時に done_msg を通知
fn start_install(
    h: HWND,
    status_id: i32,
    button_id: i32,
    done_msg: u32,
    in_progress_label: &str,
    install_fn: impl FnOnce() -> Result<(), String> + Send + 'static,
) {
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), button_id)
                .unwrap_or_default(),
            false,
        );
    }
    set_ctl_text(h, status_id, in_progress_label);
    let hwnd_isize = h.0 as isize;
    std::thread::spawn(move || {
        let result = install_fn();
        let (w, l) = match result {
            Ok(()) => (1usize, 0isize),
            Err(e) => (0usize, Box::into_raw(Box::new(e)) as isize),
        };
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_isize as *mut _)),
                done_msg,
                WPARAM(w),
                LPARAM(l),
            );
        }
    });
}

/// llama.cpp本体ダウンロードボタン押下時の処理 (SPECv0.5.3)。
/// モデル導入と同様、10秒おきの進捗をWM_LLAMA_BIN_PROGRESSで反映する。
/// variant はビルド種別選択ダイアログでユーザーが選んだもの (SPECv0.5.5)。
fn start_bin_install(h: HWND, variant: crate::llama_install::LlamaVariant) {
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_BIN_INSTALL)
                .unwrap_or_default(),
            false,
        );
    }
    set_ctl_text(h, IDC_LLAMA_BIN_STATUS, "ダウンロード中…");
    let hwnd_isize = h.0 as isize;
    std::thread::spawn(move || {
        let progress = move |downloaded: u64, total: Option<u64>| {
            let label = match total {
                Some(t) if t > 0 => format!("{}%", (downloaded * 100 / t).min(100)),
                _ => format!("{}MB取得済み", downloaded / 1_000_000),
            };
            let ptr = Box::into_raw(Box::new(label)) as isize;
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize as *mut _)),
                    WM_LLAMA_BIN_PROGRESS,
                    WPARAM(0),
                    LPARAM(ptr),
                );
            }
        };
        let result = crate::llama_install::install_binary(variant, progress);
        let (w, l) = match result {
            Ok(()) => (1usize, 0isize),
            Err(e) => (0usize, Box::into_raw(Box::new(e)) as isize),
        };
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_isize as *mut _)),
                WM_LLAMA_BIN_DONE,
                WPARAM(w),
                LPARAM(l),
            );
        }
    });
}

/// ISO8601形式の公開日時 ("2026-06-01T12:00:00Z") を "2026/06/01" 形式に整形する
/// (確認ダイアログ表示用)。日付部分の抽出に失敗したら元の文字列をそのまま返す。
fn format_release_date(published_at: &str) -> String {
    published_at
        .split('T')
        .next()
        .unwrap_or(published_at)
        .replace('-', "/")
}

/// 「更新を確認」ボタン押下時の処理 (SPECv0.5.5)。導入済みのバイナリがある状態でのみ
/// 呼ばれる (未導入なら start_bin_install を使う)。最新リリースと比較し、更新があれば
/// 確認ダイアログを出してからダウンロード・差し替える。サーバーが稼働中なら停止してから
/// 更新する(実行中のexeは上書きできないため)。
fn start_bin_check_update(h: HWND) {
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_BIN_INSTALL)
                .unwrap_or_default(),
            false,
        );
    }
    set_ctl_text(h, IDC_LLAMA_BIN_STATUS, "更新を確認中…");
    let port: u32 = get_ctl_text(h, IDC_LLAMA_PORT)
        .trim()
        .parse()
        .unwrap_or(crate::llama_server::DEFAULT_PORT);
    let hwnd_isize = h.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_isize as *mut _);
        let post_result = |w: usize, l: isize| unsafe {
            let _ = PostMessageW(Some(hwnd), WM_LLAMA_BIN_UPDATE_RESULT, WPARAM(w), LPARAM(l));
        };

        let latest = match crate::llama_install::check_for_update() {
            Ok(Some(latest)) => latest,
            Ok(None) => {
                post_result(2, 0);
                return;
            }
            Err(e) => {
                post_result(0, Box::into_raw(Box::new(e)) as isize);
                return;
            }
        };

        // MessageBoxWはワーカースレッドから呼んでも構わない(既存の同意ダイアログ等と
        // 同じパターン。worker.rs の request_consent_blocking を参照)。
        let msg = format!(
            "新しいバージョン ({}) が利用可能です。\n公開日: {}\n更新しますか?",
            latest.tag_name,
            format_release_date(&latest.published_at)
        );
        let wide = to_wide(&msg);
        let confirmed = unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(wide.as_ptr()),
                w!("llama.cppの更新"),
                MB_YESNO | MB_ICONQUESTION,
            ) == windows::Win32::UI::WindowsAndMessaging::IDYES
        };
        if !confirmed {
            post_result(3, 0);
            return;
        }

        if crate::llama_server::is_running(port) {
            let _ = crate::llama_server::stop(port);
        }

        let variant = crate::llama_install::installed_variant()
            .unwrap_or(crate::llama_install::LlamaVariant::Cpu);
        let hwnd_isize2 = hwnd_isize;
        let progress = move |downloaded: u64, total: Option<u64>| {
            let label = match total {
                Some(t) if t > 0 => format!("{}%", (downloaded * 100 / t).min(100)),
                _ => format!("{}MB取得済み", downloaded / 1_000_000),
            };
            let ptr = Box::into_raw(Box::new(label)) as isize;
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize2 as *mut _)),
                    WM_LLAMA_BIN_PROGRESS,
                    WPARAM(0),
                    LPARAM(ptr),
                );
            }
        };
        let result = crate::llama_install::update_binary(&latest, variant, progress);
        let (w, l) = match result {
            Ok(()) => (1usize, 0isize),
            Err(e) => (0usize, Box::into_raw(Box::new(e)) as isize),
        };
        post_result(w, l);
    });
}

/// モデルダウンロードボタン押下時の処理 (SPECv0.5.2追補)。start_install() と異なり、
/// 10秒おきの進捗(%または受信済みMB)をWM_LLAMA_MODEL_PROGRESSで反映する。
fn start_model_install(h: HWND) {
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_MODEL_INSTALL)
                .unwrap_or_default(),
            false,
        );
    }
    set_ctl_text(h, IDC_LLAMA_MODEL_STATUS, "取得中…");
    let hwnd_isize = h.0 as isize;
    std::thread::spawn(move || {
        let progress = move |downloaded: u64, total: Option<u64>| {
            let label = match total {
                Some(t) if t > 0 => format!("{}%", (downloaded * 100 / t).min(100)),
                _ => format!("{}MB取得済み", downloaded / 1_000_000),
            };
            let ptr = Box::into_raw(Box::new(label)) as isize;
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize as *mut _)),
                    WM_LLAMA_MODEL_PROGRESS,
                    WPARAM(0),
                    LPARAM(ptr),
                );
            }
        };
        let result = crate::llama_install::install_model(progress);
        let (w, l) = match result {
            Ok(()) => (1usize, 0isize),
            Err(e) => (0usize, Box::into_raw(Box::new(e)) as isize),
        };
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_isize as *mut _)),
                WM_LLAMA_MODEL_DONE,
                WPARAM(w),
                LPARAM(l),
            );
        }
    });
}

/// mmproj(画像入力対応)のダウンロードボタン押下時の処理 (SPECv0.5.2追補)。
/// 進捗を10秒おきに反映する。
fn start_mmproj_install(h: HWND) {
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_LLAMA_MMPROJ_INSTALL)
                .unwrap_or_default(),
            false,
        );
    }
    set_ctl_text(h, IDC_LLAMA_MMPROJ_STATUS, "取得中…");
    let hwnd_isize = h.0 as isize;
    std::thread::spawn(move || {
        let progress = move |downloaded: u64, total: Option<u64>| {
            let label = match total {
                Some(t) if t > 0 => format!("{}%", (downloaded * 100 / t).min(100)),
                _ => format!("{}MB取得済み", downloaded / 1_000_000),
            };
            let ptr = Box::into_raw(Box::new(label)) as isize;
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize as *mut _)),
                    WM_LLAMA_MMPROJ_PROGRESS,
                    WPARAM(0),
                    LPARAM(ptr),
                );
            }
        };
        let result = crate::llama_install::install_mmproj(progress);
        let (w, l) = match result {
            Ok(()) => (1usize, 0isize),
            Err(e) => (0usize, Box::into_raw(Box::new(e)) as isize),
        };
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_isize as *mut _)),
                WM_LLAMA_MMPROJ_DONE,
                WPARAM(w),
                LPARAM(l),
            );
        }
    });
}

/// プロファイルのモデル取得ボタン押下時の処理。結果はWM_PROF_CONN_RESULTで通知し、
/// (プロファイル名, メッセージ, モデル候補一覧) のタプルをlparamに載せる。
fn start_profile_test_connection(h: HWND) {
    let sel = combo_sel(h, IDC_PROF_LIST);
    let Some(prof) = PROFILES.with(|p| p.borrow().get(sel).cloned()) else {
        return;
    };
    unsafe {
        let _ = EnableWindow(
            windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), IDC_PROF_TEST_CONN)
                .unwrap_or_default(),
            false,
        );
    }
    set_ctl_text(h, IDC_PROF_CONN_STATUS, "確認中…");
    let hwnd_isize = h.0 as isize;
    let profile_name = prof.name.clone();
    std::thread::spawn(move || {
        let result = crate::llm_api::check_connection(&prof);
        let (w, msg, models): (usize, String, Vec<String>) = match result {
            Ok(r) if r.model_ids.is_empty() => (
                1,
                r.detail
                    .unwrap_or_else(|| "接続成功 (モデル一覧は空でした)".to_string()),
                Vec::new(),
            ),
            Ok(r) => (
                1,
                format!("取得成功 ({}モデル)", r.model_ids.len()),
                r.model_ids,
            ),
            Err(e) => (0, e, Vec::new()),
        };
        let l = Box::into_raw(Box::new((profile_name, msg, models))) as isize;
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_isize as *mut _)),
                WM_PROF_CONN_RESULT,
                WPARAM(w),
                LPARAM(l),
            );
        }
    });
}

/// インストール完了通知 (WM_PADDLE_DONE / WM_ONNX_DONE) の共通処理
fn handle_install_done(
    h: HWND,
    wparam: WPARAM,
    lparam: LPARAM,
    refresh: fn(HWND),
    success_msg: &str,
) {
    if wparam.0 == 1 {
        refresh(h);
        unsafe {
            let wide = to_wide(success_msg);
            MessageBoxW(
                Some(h),
                PCWSTR(wide.as_ptr()),
                crate::util::display_name_pcwstr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    } else {
        let msg = unsafe { *Box::from_raw(lparam.0 as *mut String) };
        refresh(h);
        unsafe {
            let wide = to_wide(&msg);
            MessageBoxW(
                Some(h),
                PCWSTR(wide.as_ptr()),
                w!("インストールエラー"),
                MB_OK,
            );
        }
    }
}

/// プロンプト編集ウィンドウの保存からの同期 (SPECv0.4.7 §4.3):
/// 設定画面が開いていればメモリ上 PROFILES の該当プロファイルの該当プロンプトを更新する。
/// 他フィールドの未保存編集 (UI上の入力) には触れない。
pub fn update_prompt_in_memory(name: &str, kind: crate::prompt_edit::PromptKind, text: &str) {
    if !is_open() {
        return;
    }
    PROFILES.with(|p| {
        if let Some(prof) = p.borrow_mut().iter_mut().find(|x| x.name == name) {
            match kind {
                crate::prompt_edit::PromptKind::Translate => {
                    prof.translate_prompt = text.to_string()
                }
                crate::prompt_edit::PromptKind::Ocr => prof.ocr_prompt = text.to_string(),
                crate::prompt_edit::PromptKind::Explain => prof.explain_prompt = text.to_string(),
            }
        }
    });
}

/// 設定の即時保存 (SPECv0.4.7 改): 変更をディスクへ保存し main へ再読込を通知する
fn auto_save(h: HWND, ask_consent: bool) {
    if CLOSING.with(|f| *f.borrow()) {
        return;
    }
    save(h, ask_consent);
    unsafe {
        let _ = PostMessageW(
            Some(crate::app_state::main_hwnd()),
            crate::app_state::WM_APP_CFG,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// 最大応答トークン数の入力欄を解釈する (SPECv0.5.3)。
/// 解釈不能・空欄は既定値。0 は「プロバイダ既定に任せる」として許容する。
fn parse_max_tokens(h: HWND) -> u32 {
    get_ctl_text(h, IDC_PROF_MAXTOK)
        .trim()
        .parse()
        .unwrap_or(crate::config::DEFAULT_MAX_TOKENS)
        .min(1_000_000)
}

/// 既存名と衝突しないプロファイル名を生成する ("base のコピー" → "base のコピー2" ...)
fn unique_copy_name(profiles: &[crate::config::ApiProfile], base: &str) -> String {
    let first = format!("{base} のコピー");
    if !profiles.iter().any(|x| x.name == first) {
        return first;
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base} のコピー{n}");
        if !profiles.iter().any(|x| x.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// 「新規」用のプレースホルダ名を生成する ("新規プロファイル" → "新規プロファイル2" ...)
fn unique_new_name(profiles: &[crate::config::ApiProfile]) -> String {
    const BASE: &str = "新規プロファイル";
    if !profiles.iter().any(|x| x.name == BASE) {
        return BASE.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{BASE}{n}");
        if !profiles.iter().any(|x| x.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// 【新規】ボタン (SPECv0.5.5): 既定値のプロファイルを直ちにリストへ確定・保存する。
/// 「未保存の新規」状態を作らないことで保存忘れを防ぐ。名前欄の編集は
/// [commit_profile_edit] が選択中の行へその場で反映する。
fn create_new_profile(h: HWND) {
    let idx = PROFILES.with(|p| {
        let mut profiles = p.borrow_mut();
        let name = unique_new_name(&profiles);
        let api_type = API_TYPE_ORDER[0].clone();
        let prof = crate::config::ApiProfile {
            model_name: api_type.default_model().to_string(),
            api_url: api_type.default_url().to_string(),
            name,
            api_type,
            api_key_enc: String::new(),
            cli_path: String::new(),
            ocr_prompt: crate::config::DEFAULT_GEMINI_OCR_PROMPT.to_string(),
            translate_prompt: crate::config::DEFAULT_GEMINI_TRANSLATE_PROMPT.to_string(),
            explain_prompt: crate::config::DEFAULT_GEMINI_EXPLAIN_PROMPT.to_string(),
            max_tokens: crate::config::DEFAULT_MAX_TOKENS,
        };
        profiles.push(prof);
        profiles.len() - 1
    });
    refill_profile_combo(h, idx);
    load_profile_to_ui(h, idx);
    update_prof_default_btn(h);
    auto_save(h, false);
}

/// 【複製】ボタン (SPECv0.5.5: 別名保存の置き換え)。選択中のプロファイルを新しい名前で
/// 直ちに複製・保存し、保存先を確定させる。以降の編集は [commit_profile_edit] が
/// その複製先へ自動保存するため、別途「保存」を押す必要が無い。
fn duplicate_profile(h: HWND) {
    let sel = combo_sel(h, IDC_PROF_LIST);
    let idx = PROFILES.with(|p| {
        let mut profiles = p.borrow_mut();
        let src = profiles.get(sel)?.clone();
        let new_name = unique_copy_name(&profiles, &src.name);
        let mut dup = src;
        dup.name = new_name;
        profiles.push(dup);
        Some(profiles.len() - 1)
    });
    let Some(idx) = idx else { return };
    refill_profile_combo(h, idx);
    load_profile_to_ui(h, idx);
    update_prof_default_btn(h);
    auto_save(h, false);
}

/// プロファイル編集欄 (名前/種別/URL/キー/モデル/最大Token) の変更を、選択中の行へ
/// その場で反映して即保存する (SPECv0.5.5: 保存ボタン押し忘れ対策)。
/// 名前欄が空欄、または他の行と重複する場合は変更前の名前へ戻す。
fn commit_profile_edit(h: HWND) {
    let sel = combo_sel(h, IDC_PROF_LIST);
    // 0: 変更なし, 1: 改名成功, 2: 改名拒否 (空欄/重複)
    let result = PROFILES.with(|p| {
        let mut profiles = p.borrow_mut();
        profiles.get(sel)?;
        let old_name = profiles[sel].name.clone();
        let typed_name = get_ctl_text(h, IDC_PROF_NAME).trim().to_string();
        let (outcome, final_name) = if typed_name == old_name {
            (0u8, old_name.clone())
        } else if typed_name.is_empty()
            || profiles
                .iter()
                .enumerate()
                .any(|(i, x)| i != sel && x.name == typed_name)
        {
            (2u8, old_name.clone())
        } else {
            (1u8, typed_name)
        };
        let prof = &mut profiles[sel];
        prof.name = final_name.clone();
        let api_type =
            API_TYPE_ORDER[combo_sel(h, IDC_PROF_TYPE).min(API_TYPE_ORDER.len() - 1)].clone();
        prof.api_type = api_type.clone();
        prof.model_name = get_ctl_text(h, IDC_PROF_MODEL).trim().to_string();
        let location = get_ctl_text(h, IDC_PROF_URL).trim().to_string();
        if api_type.is_cli() {
            prof.cli_path = location;
            prof.api_url.clear();
            prof.set_key("");
        } else {
            prof.api_url = location;
            prof.cli_path.clear();
            prof.set_key(get_ctl_text(h, IDC_PROF_KEY).trim());
        }
        prof.max_tokens = parse_max_tokens(h);
        Some((outcome, old_name, final_name))
    });
    let Some((outcome, old_name, final_name)) = result else {
        return;
    };
    if outcome == 2 {
        set_ctl_text(h, IDC_PROF_NAME, &final_name);
        unsafe {
            MessageBoxW(
                Some(h),
                w!("プロファイル名を空欄・重複にはできません"),
                w!("エラー"),
                MB_OK,
            );
        }
    } else if outcome == 1 && DEFAULT_PROFILE.with(|d| *d.borrow() == old_name) {
        DEFAULT_PROFILE.with(|d| *d.borrow_mut() = final_name);
    }
    refill_profile_combo(h, sel);
    update_prof_default_btn(h);
    auto_save(h, false);
}

/// プロンプト編集ボタン (SPECv0.4.7 §6.1): プロンプト編集ウィンドウ (モードA) を開く。
/// プロファイル編集欄は各コントロールのフォーカス喪失時に既に自動保存されているため
/// (SPECv0.5.5)、事前の保存確認は不要。
fn open_prompt_editor(h: HWND, kind: crate::prompt_edit::PromptKind) {
    let name = get_ctl_text(h, IDC_PROF_NAME).trim().to_string();
    let (profiles, active_idx) = PROFILES.with(|p| {
        let profiles = p.borrow();
        let list: Vec<crate::prompt_edit::ProfilePrompt> = profiles
            .iter()
            .map(|x| crate::prompt_edit::ProfilePrompt {
                name: x.name.clone(),
                template: match kind {
                    crate::prompt_edit::PromptKind::Translate => x.translate_prompt.clone(),
                    crate::prompt_edit::PromptKind::Ocr => x.ocr_prompt.clone(),
                    crate::prompt_edit::PromptKind::Explain => x.explain_prompt.clone(),
                },
            })
            .collect();
        let idx = profiles.iter().position(|x| x.name == name).unwrap_or(0);
        (list, idx)
    });
    if profiles.is_empty() {
        return;
    }
    // 設定画面の近傍に表示する
    let pos = unsafe {
        let mut r = windows::Win32::Foundation::RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut r);
        Some((r.left + 60, r.top + 60))
    };
    let inst = unsafe {
        HINSTANCE(
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .map(|m| m.0)
                .unwrap_or(std::ptr::null_mut()),
        )
    };
    crate::prompt_edit::open(
        inst,
        h,
        pos,
        kind,
        profiles,
        active_idx,
        None,
        None,
        Box::new(move |n, t| crate::prompt_edit::save_prompt_to_config(kind, n, t)),
        None,
    );
}

/// 既定ブラウザで指定URLを開く
fn open_url(h: HWND, url: &str) {
    unsafe {
        let wide_op = to_wide("open");
        let wide_url = to_wide(url);
        let _ = ShellExecuteW(
            Some(h),
            PCWSTR(wide_op.as_ptr()),
            PCWSTR(wide_url.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn save(h: HWND, ask_consent: bool) {
    let mut cfg = Config::load();
    cfg.text_capture_key = selected_text_capture_key(h).into();
    cfg.hold_key = selected_key(h, IDC_HOLDKEY);
    cfg.hold_key2 = selected_key(h, IDC_HOLDKEY2);
    cfg.poll_ms = get_ctl_text(h, IDC_POLL)
        .trim()
        .parse()
        .unwrap_or(100)
        .clamp(20, 1000);
    cfg.pin_hold_seconds = get_ctl_text(h, IDC_PIN_HOLD).trim().parse().unwrap_or(3);
    let hk = get_ctl_text(h, IDC_HOTKEY);
    let region = crate::config::parse_hotkey(&hk);
    let text = get_ctl_text(h, IDC_INSTANT_TEXT);
    let image = get_ctl_text(h, IDC_INSTANT_IMAGE);
    if crate::copy_shortcuts::Shortcuts::parse(
        &text,
        &image,
        region.unwrap_or_else(|| cfg.region_hotkey_parsed()),
    )
    .is_ok()
    {
        cfg.instant_text_shortcut = text.trim().into();
        cfg.instant_image_shortcut = image.trim().into();
        if region.is_some() {
            cfg.region_hotkey = hk.trim().into();
        }
    }
    cfg.default_ocr = OCR_KEYS[combo_sel(h, IDC_OCR).min(OCR_KEYS.len() - 1)].to_string();
    cfg.default_translator = TR_KEYS[combo_sel(h, IDC_TR).min(TR_KEYS.len() - 1)].to_string();
    cfg.source_lang = LANGS[combo_sel(h, IDC_SRCLANG).min(LANGS.len() - 1)].to_string();
    cfg.target_lang = LANGS[combo_sel(h, IDC_LANG).min(LANGS.len() - 1)].to_string();
    cfg.deepl_key_enc = util::dpapi_encrypt(get_ctl_text(h, IDC_DEEPL).trim());
    cfg.google_key_enc = util::dpapi_encrypt(get_ctl_text(h, IDC_GOOGLE).trim());

    PROFILES.with(|p| {
        cfg.api_profiles = p.borrow().clone();
    });
    // 既定LLMプロファイルは default_api_profile にのみ反映する。active_api_profile
    // (セッションで使用中のプロファイル) には触れず、現行オーバーレイに波及させない。
    // 【既定にする】ボタンでのみ変更される DEFAULT_PROFILE をそのまま書き込む。
    let default_name = DEFAULT_PROFILE.with(|d| d.borrow().clone());
    if cfg.api_profiles.iter().any(|p| p.name == default_name) {
        cfg.default_api_profile = default_name;
    }

    // 旧単体Run設定は読み取りのみ。本体側で予約し、既存の外部予約には触れない。
    cfg.boss_guard = check_get(h, IDC_BOSS_GUARD);
    cfg.perf_log = check_get(h, IDC_PERFLOG);
    cfg.log_enabled = check_get(h, IDC_LOG_ENABLED);
    cfg.debug_mode = check_get(h, IDC_DEBUG_MODE);
    cfg.send_full_screenshot_to_llm = check_get(h, IDC_SEND_FULL_SCREENSHOT_TO_LLM);
    cfg.detect_enabled = check_get(h, IDC_DETECT_MODE);
    cfg.detect_key = selected_key(h, IDC_DETECT_KEY);
    cfg.detect_key2 = selected_key(h, IDC_DETECT_KEY2);
    cfg.preview_detect_enabled = check_get(h, IDC_PREVIEW_DETECT_MODE);
    cfg.overlay_theme =
        THEME_KEYS[combo_sel(h, IDC_OVERLAY_THEME).min(THEME_KEYS.len() - 1)].to_string();
    cfg.log_max_records = get_ctl_text(h, IDC_LOG_MAX)
        .trim()
        .parse()
        .unwrap_or(5000)
        .clamp(100, 100000);
    cfg.llama_auto_start = check_get(h, IDC_LLAMA_AUTOSTART);
    cfg.llama_port = get_ctl_text(h, IDC_LLAMA_PORT)
        .trim()
        .parse()
        .unwrap_or(crate::llama_server::DEFAULT_PORT)
        .clamp(1024, 65535);
    cfg.llama_model_path = get_ctl_text(h, IDC_LLAMA_MODEL_PATH).trim().to_string();
    cfg.llama_mmproj_path = get_ctl_text(h, IDC_LLAMA_MMPROJ_PATH).trim().to_string();

    // 既定エンジンがクラウド/外部送信を伴う場合の同意確認 (SPEC §9)。
    // 即時保存化に伴い、既定エンジンのコンボを変更したときだけ確認する
    // (毎回の自動保存でダイアログを出さないため)。
    if ask_consent {
        confirm_default_consents(h, &mut cfg);
    }

    cfg.save();
}

fn confirm_default_consents(h: HWND, cfg: &mut Config) {
    // LLM経由の場合、実際に使われるのは既定LLMプロファイル。ローカル(非外部URL)なら
    // 外部送信は発生しないため同意を求めない (SPECv0.5.3)。
    let llm_external = cfg
        .api_profiles
        .iter()
        .find(|p| p.name == cfg.default_api_profile)
        .is_none_or(|p| p.is_external());
    unsafe {
        let tr_external = match cfg.default_translator.as_str() {
            "deepl" | "google" => true,
            "llm" => llm_external,
            _ => false,
        };
        if tr_external && !cfg.consent_text {
            let r = MessageBoxW(
                Some(h),
                w!("既定の翻訳エンジンはOCR済みテキストを外部サービスへ送信します。許可しますか?"),
                w!("外部送信の同意"),
                MB_YESNO,
            );
            cfg.consent_text = r.0 == 6; // IDYES
        }
        if cfg.default_ocr == "llm" && llm_external && !cfg.consent_image {
            let r = MessageBoxW(
                Some(h),
                w!("既定のOCRエンジンはキャプチャ画像を外部サービスへ送信します。許可しますか?"),
                w!("外部送信の同意"),
                MB_YESNO,
            );
            cfg.consent_image = r.0 == 6;
        }
    }
}

fn current_key_conditions(h: HWND) -> (String, String, String, String) {
    (
        selected_key(h, IDC_HOLDKEY),
        selected_key(h, IDC_HOLDKEY2),
        selected_key(h, IDC_DETECT_KEY),
        selected_key(h, IDC_DETECT_KEY2),
    )
}

fn selected_text_capture_key(h: HWND) -> &'static str {
    TEXT_CAPTURE_KEYS
        .get(combo_sel(h, IDC_TEXT_CAPTURE_KEY))
        .copied()
        .unwrap_or("なし")
}

fn update_key_conflict_label(h: HWND) {
    let (hold_first, hold_second, preview_first, preview_second) = current_key_conditions(h);
    let region = crate::config::parse_hotkey(&get_ctl_text(h, IDC_HOTKEY))
        .unwrap_or_else(|| Config::load().region_hotkey_parsed());
    let shortcuts = crate::copy_shortcuts::Shortcuts::parse(
        &get_ctl_text(h, IDC_INSTANT_TEXT),
        &get_ctl_text(h, IDC_INSTANT_IMAGE),
        region,
    );
    let message = if let Err(message) = shortcuts {
        message
    } else if Config::key_conditions_conflict(
        &hold_first,
        &hold_second,
        &preview_first,
        &preview_second,
    ) {
        "キーが重複しています（設定は保存されます）"
    } else if Config::text_capture_conflicts(
        selected_text_capture_key(h),
        (&hold_first, &hold_second),
        (&preview_first, &preview_second),
    ) {
        "キーが重複しています（テキストキャプチャは無効）"
    } else {
        ""
    };
    set_ctl_text(h, IDC_KEY_CONFLICT, message);
}

fn handle_key_combo_change(h: HWND, changed_id: i32) {
    let pair = match changed_id {
        IDC_HOLDKEY | IDC_HOLDKEY2 => (IDC_HOLDKEY, IDC_HOLDKEY2),
        IDC_DETECT_KEY | IDC_DETECT_KEY2 => (IDC_DETECT_KEY, IDC_DETECT_KEY2),
        _ => return,
    };
    if changed_id == pair.0 {
        let first = selected_key(h, pair.0);
        let second = selected_key(h, pair.1);
        let second = normalized_second_key(&first, &second).to_string();
        populate_key_pair(h, pair.0, pair.1, &first, &second);
    }
    auto_save(h, false);
    update_key_conflict_label(h);
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CTLCOLORSTATIC => {
            let conflict = get_dlg_item(h, IDC_KEY_CONFLICT);
            if lparam.0 == conflict.0 as isize {
                let hdc = HDC(wparam.0 as *mut _);
                unsafe {
                    SetTextColor(hdc, COLORREF(0x0000_00FF));
                    SetBkMode(hdc, TRANSPARENT);
                    let brush = GetSysColorBrush(COLOR_BTNFACE);
                    return LRESULT(brush.0 as isize);
                }
            }
            unsafe { DefWindowProcW(h, msg, wparam, lparam) }
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let notif = ((wparam.0 >> 16) & 0xFFFF) as u32;
            // 設定の即時保存 (SPECv0.4.7 改): コンボは選択変更時、チェックボックスは
            // クリック時、エディットはフォーカス喪失時に自動保存する。
            // プロファイル編集欄 (名前/種別/URL/キー/モデル) も選択中の行へ同様に自動保存する
            // (SPECv0.5.5: [commit_profile_edit] 参照。保存ボタン押し忘れ対策)。
            match id {
                IDC_TEXT_CAPTURE_KEY
                    if notif == windows::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE =>
                {
                    auto_save(h, false);
                    update_key_conflict_label(h);
                }
                IDC_HOLDKEY | IDC_HOLDKEY2 | IDC_DETECT_KEY | IDC_DETECT_KEY2
                    if notif == windows::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE =>
                {
                    handle_key_combo_change(h, id);
                }
                IDC_SRCLANG | IDC_LANG | IDC_OVERLAY_THEME
                    if notif == windows::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE =>
                {
                    auto_save(h, false);
                }
                IDC_OCR | IDC_TR
                    if notif == windows::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE =>
                {
                    // 既定エンジンの変更は外部送信の同意確認を伴う
                    auto_save(h, true);
                    update_explanations(h);
                }
                IDC_AUTOSTART
                | IDC_BOSS_GUARD
                | IDC_PERFLOG
                | IDC_LOG_ENABLED
                | IDC_DEBUG_MODE
                | IDC_SEND_FULL_SCREENSHOT_TO_LLM
                | IDC_DETECT_MODE
                | IDC_PREVIEW_DETECT_MODE
                | IDC_LLAMA_AUTOSTART
                    if notif == BN_CLICKED =>
                {
                    auto_save(h, false);
                    if id == IDC_BOSS_GUARD {
                        apply_boss_guard(h, check_get(h, IDC_BOSS_GUARD));
                    }
                }
                IDC_INSTANT_TEXT | IDC_INSTANT_IMAGE | IDC_HOTKEY if notif == EN_KILLFOCUS => {
                    auto_save(h, false);
                    update_key_conflict_label(h);
                }
                IDC_POLL | IDC_PIN_HOLD | IDC_DEEPL | IDC_GOOGLE | IDC_LOG_MAX
                    if notif == EN_KILLFOCUS =>
                {
                    auto_save(h, false);
                }
                IDC_LLAMA_MODEL_PATH | IDC_LLAMA_MMPROJ_PATH if notif == EN_KILLFOCUS => {
                    auto_save(h, false);
                    refresh_llama_status(h);
                }
                IDC_LLAMA_PORT if notif == EN_KILLFOCUS => {
                    // ポート変更をllama.cpp種別プロファイルのURLへも反映する (SPECv0.5.5)。
                    // ユーザーが手動でURLを別サーバへ向けている場合は上書きしない。
                    let old_port = Config::load().llama_port;
                    let new_port: u32 = get_ctl_text(h, IDC_LLAMA_PORT)
                        .trim()
                        .parse()
                        .unwrap_or(crate::llama_server::DEFAULT_PORT)
                        .clamp(1024, 65535);
                    update_llama_profile_urls_for_port(old_port, new_port);
                    auto_save(h, false);
                    load_profile_to_ui(h, combo_sel(h, IDC_PROF_LIST));
                    refresh_llama_status(h);
                }
                _ => {}
            }
            match id {
                IDC_CLOSE => unsafe {
                    // WM_CLOSE 経由でモードAプロンプト編集ウィンドウの連動クローズ処理を通す
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                },
                IDC_CONSENT_RESET => {
                    let mut cfg = Config::load();
                    cfg.consent_text = false;
                    cfg.consent_image = false;
                    cfg.save();
                    unsafe {
                        let _ = PostMessageW(
                            Some(crate::app_state::main_hwnd()),
                            crate::app_state::WM_APP_CFG,
                            WPARAM(0),
                            LPARAM(0),
                        );
                        MessageBoxW(
                            Some(h),
                            w!("外部送信の同意状態をリセットしました。"),
                            crate::util::display_name_pcwstr(),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                }
                IDC_RESET_SETTINGS => unsafe {
                    let r = MessageBoxW(
                        Some(h),
                        w!(
                            "設定を初期状態にリセットします。この操作は元に戻せません。\nリセット後、アプリを自動的に再起動します。よろしいですか?"
                        ),
                        w!("設定のリセット"),
                        MB_YESNO | MB_ICONWARNING,
                    );
                    if r.0 == 6 {
                        // IDYES
                        let _ = std::fs::remove_file(Config::path());
                        if let Ok(exe) = std::env::current_exe() {
                            // 旧プロセスがミューテックスを解放し終える前に新プロセスが起動する
                            // 可能性があるため、新プロセス側で再試行させる (main.rs 参照)。
                            let _ = std::process::Command::new(exe)
                                .arg("--restart-wait")
                                .spawn();
                        }
                        CLOSING.with(|f| *f.borrow_mut() = true);
                        let _ = DestroyWindow(h);
                        let _ = DestroyWindow(crate::app_state::main_hwnd());
                    }
                },
                IDC_PADDLE_INSTALL => {
                    start_install(
                        h,
                        IDC_PADDLE_STATUS,
                        IDC_PADDLE_INSTALL,
                        WM_PADDLE_DONE,
                        "ダウンロード中…",
                        crate::paddle_install::install,
                    );
                }
                IDC_ONNX_INSTALL => {
                    start_install(
                        h,
                        IDC_ONNX_STATUS,
                        IDC_ONNX_INSTALL,
                        WM_ONNX_DONE,
                        "ダウンロード中…",
                        crate::onnx_translate_install::install,
                    );
                }
                IDC_LLAMA_BIN_INSTALL => {
                    if crate::llama_install::installed() {
                        start_bin_check_update(h);
                    } else {
                        // 未導入時はビルド種別(CPU/CUDA/Radeon)を選ばせる (SPECv0.5.5)。
                        // 検出したGPUベンダーに応じて推奨マークを付ける。
                        let gpu = crate::gpu_detect::detect();
                        if let Some(variant) = crate::llama_variant_dialog::show(h, gpu) {
                            start_bin_install(h, variant);
                        }
                    }
                }
                IDC_LLAMA_BIN_DELETE => {
                    let port: u32 = get_ctl_text(h, IDC_LLAMA_PORT)
                        .trim()
                        .parse()
                        .unwrap_or(crate::llama_server::DEFAULT_PORT);
                    let msg = "導入済みのllama.cppサーバー本体を停止して削除しますか?\n(言語モデル・mmprojファイルは削除されません)";
                    let confirmed = unsafe {
                        MessageBoxW(
                            Some(h),
                            PCWSTR(to_wide(msg).as_ptr()),
                            w!("llama.cppの削除"),
                            MB_YESNO | MB_ICONWARNING,
                        ) == windows::Win32::UI::WindowsAndMessaging::IDYES
                    };
                    if confirmed {
                        if crate::llama_server::is_running(port) {
                            let _ = crate::llama_server::stop(port);
                        }
                        if let Err(e) = crate::llama_install::uninstall_binary() {
                            unsafe {
                                MessageBoxW(
                                    Some(h),
                                    PCWSTR(to_wide(&e).as_ptr()),
                                    w!("削除エラー"),
                                    MB_OK,
                                );
                            }
                        }
                        refresh_llama_status(h);
                    }
                }
                IDC_LLAMA_MODEL_INSTALL => unsafe {
                    // 初回ダウンロード前に容量(約3GB)を警告し、同意を得てから開始する (SPECv0.5.2追補)。
                    let r = MessageBoxW(
                        Some(h),
                        w!(
                            "Gemma 4 E2Bモデルをダウンロードします。ファイルサイズは約3GBあり、回線速度によっては数分〜数十分かかります。\nダウンロードを開始しますか?"
                        ),
                        w!("モデルのダウンロード確認"),
                        MB_YESNO | MB_ICONWARNING,
                    );
                    if r == windows::Win32::UI::WindowsAndMessaging::IDYES {
                        start_model_install(h);
                    }
                },
                IDC_LLAMA_TOGGLE => {
                    let port: u32 = get_ctl_text(h, IDC_LLAMA_PORT)
                        .trim()
                        .parse()
                        .unwrap_or(crate::llama_server::DEFAULT_PORT);
                    if crate::llama_server::is_running(port) {
                        if let Err(e) = crate::llama_server::stop(port) {
                            unsafe {
                                let wide = to_wide(&e);
                                MessageBoxW(
                                    Some(h),
                                    PCWSTR(wide.as_ptr()),
                                    w!("サーバー停止エラー"),
                                    MB_OK,
                                );
                            }
                        }
                        refresh_llama_status(h);
                    } else {
                        let model = crate::llama_install::resolve_model_path(&get_ctl_text(
                            h,
                            IDC_LLAMA_MODEL_PATH,
                        ));
                        // mmprojが存在すれば画像入力対応込みで起動する。無ければテキスト専用。
                        let mmproj = Some(crate::llama_install::resolve_mmproj_path(
                            &get_ctl_text(h, IDC_LLAMA_MMPROJ_PATH),
                        ))
                        .filter(|p| p.is_file());
                        start_install(
                            h,
                            IDC_LLAMA_SERVER_STATUS,
                            IDC_LLAMA_TOGGLE,
                            WM_LLAMA_SERVER_DONE,
                            "起動中…",
                            move || crate::llama_server::start(port, &model, mmproj.as_deref()),
                        );
                    }
                }
                IDC_LLAMA_MODEL_BROWSE => {
                    if let Some(path) = browse_gguf_file(h, IDC_LLAMA_MODEL_PATH) {
                        set_ctl_text(h, IDC_LLAMA_MODEL_PATH, &path);
                        auto_save(h, false);
                        refresh_llama_status(h);
                    }
                }
                IDC_LLAMA_MMPROJ_BROWSE => {
                    if let Some(path) = browse_gguf_file(h, IDC_LLAMA_MMPROJ_PATH) {
                        set_ctl_text(h, IDC_LLAMA_MMPROJ_PATH, &path);
                        auto_save(h, false);
                        refresh_llama_status(h);
                    }
                }
                IDC_LLAMA_MMPROJ_INSTALL => unsafe {
                    let r = MessageBoxW(
                        Some(h),
                        w!(
                            "mmproj(画像入力対応)ファイルをダウンロードします。ファイルサイズは約550MBあります。\nダウンロードを開始しますか?"
                        ),
                        w!("mmprojのダウンロード確認"),
                        MB_YESNO | MB_ICONWARNING,
                    );
                    if r == windows::Win32::UI::WindowsAndMessaging::IDYES {
                        start_mmproj_install(h);
                    }
                },
                IDC_GITHUB_LINK => open_url(h, GITHUB_REPO_URL),
                IDC_CHECK_UPDATE => open_url(h, GITHUB_RELEASES_PAGE_URL),
                IDC_DEEPL_URL => open_url(h, DEEPL_KEY_URL),
                IDC_GOOGLE_URL => open_url(h, GOOGLE_KEY_URL),
                IDC_PROF_KEY_URL => {
                    let t =
                        &API_TYPE_ORDER[combo_sel(h, IDC_PROF_TYPE).min(API_TYPE_ORDER.len() - 1)];
                    let url = t.key_url();
                    if !url.is_empty() {
                        open_url(h, url);
                    }
                }
                IDC_PROF_TEST_CONN => start_profile_test_connection(h),
                IDC_PROMPT_TR_BTN => {
                    open_prompt_editor(h, crate::prompt_edit::PromptKind::Translate)
                }
                IDC_PROMPT_OCR_BTN => open_prompt_editor(h, crate::prompt_edit::PromptKind::Ocr),
                IDC_PROMPT_EXP_BTN => {
                    open_prompt_editor(h, crate::prompt_edit::PromptKind::Explain)
                }
                IDC_PROF_LIST | IDC_PROF_TYPE => {
                    if notif == windows::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE {
                        if id == IDC_PROF_LIST {
                            load_profile_to_ui(h, combo_sel(h, IDC_PROF_LIST));
                            update_prof_default_btn(h);
                            // アクティブプロファイルの変更を即保存する
                            auto_save(h, false);
                        } else {
                            // 種別切替: モデル名・URLをその種別の既定値に置き換え、選択中の行へ自動保存する
                            let t = &API_TYPE_ORDER
                                [combo_sel(h, IDC_PROF_TYPE).min(API_TYPE_ORDER.len() - 1)];
                            refill_model_combo(h, t, &[], t.default_model());
                            set_ctl_text(h, IDC_PROF_URL, t.default_url());
                            if t.is_cli() {
                                set_ctl_text(h, IDC_PROF_KEY, "");
                            }
                            commit_profile_edit(h);
                            update_profile_kind_controls(h, t);
                        }
                    }
                }
                IDC_PROF_MODEL
                    if notif == windows::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE
                        || notif == CBN_KILLFOCUS =>
                {
                    commit_profile_edit(h);
                }
                IDC_PROF_NAME | IDC_PROF_URL | IDC_PROF_KEY | IDC_PROF_MAXTOK
                    if notif == EN_KILLFOCUS =>
                {
                    commit_profile_edit(h);
                }
                IDC_PROF_NEW => create_new_profile(h),
                IDC_PROF_DUP => duplicate_profile(h),
                IDC_PROF_DEL => {
                    let deleted = PROFILES.with(|p| {
                        let mut profiles = p.borrow_mut();
                        if profiles.len() <= 1 {
                            unsafe {
                                MessageBoxW(
                                    Some(h),
                                    w!("最低1つは残す必要があります"),
                                    w!("エラー"),
                                    MB_OK,
                                );
                            }
                            return false;
                        }
                        let sel = combo_sel(h, IDC_PROF_LIST);
                        if let Some(target) = profiles.get(sel) {
                            let msg =
                                to_wide(&format!("プロファイル「{}」を削除しますか?", target.name));
                            let r = unsafe {
                                MessageBoxW(
                                    Some(h),
                                    PCWSTR(msg.as_ptr()),
                                    w!("プロファイルの削除"),
                                    MB_YESNO | MB_ICONWARNING,
                                )
                            };
                            if r.0 != 6 {
                                // IDYES 以外は削除しない
                                return false;
                            }
                        }
                        if sel < profiles.len() {
                            let removed_name = profiles[sel].name.clone();
                            profiles.remove(sel);
                            // 既定プロファイルを削除した場合は残りの先頭へ繰り上げる (宙に浮いた
                            // default_api_profile 参照によるLLM機能の全停止を防ぐ)。
                            if DEFAULT_PROFILE.with(|d| *d.borrow() == removed_name)
                                && let Some(first) = profiles.first()
                            {
                                DEFAULT_PROFILE.with(|d| *d.borrow_mut() = first.name.clone());
                            }
                            true
                        } else {
                            false
                        }
                    });
                    if deleted {
                        refill_profile_combo(h, 0);
                        load_profile_to_ui(h, 0);
                        update_prof_default_btn(h);
                        auto_save(h, false);
                    }
                }
                IDC_PROF_SET_DEFAULT => {
                    let sel = combo_sel(h, IDC_PROF_LIST);
                    let name = PROFILES.with(|p| p.borrow().get(sel).map(|x| x.name.clone()));
                    if let Some(name) = name {
                        DEFAULT_PROFILE.with(|d| *d.borrow_mut() = name);
                        refill_profile_combo(h, sel);
                        update_prof_default_btn(h);
                        auto_save(h, false);
                    }
                }
                IDC_OPEN_LOG => {
                    let inst = unsafe {
                        windows::Win32::Foundation::HINSTANCE(
                            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                                .map(|m| m.0)
                                .unwrap_or(std::ptr::null_mut()),
                        )
                    };
                    crate::logviewer::open(inst);
                }
                IDC_OCR_PRIORITY_APPS => {
                    crate::ocr_priority_dialog::open(h);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_PADDLE_DONE => {
            handle_install_done(
                h,
                wparam,
                lparam,
                refresh_paddle_status,
                "PaddleOCRのモデルをインストールしました。",
            );
            LRESULT(0)
        }
        WM_ONNX_DONE => {
            handle_install_done(
                h,
                wparam,
                lparam,
                refresh_onnx_status,
                "ローカルONNX翻訳モデルをインストールしました。",
            );
            LRESULT(0)
        }
        WM_LLAMA_BIN_PROGRESS => {
            let label = unsafe { *Box::from_raw(lparam.0 as *mut String) };
            set_ctl_text(h, IDC_LLAMA_BIN_STATUS, &label);
            LRESULT(0)
        }
        WM_LLAMA_BIN_DONE => {
            handle_install_done(
                h,
                wparam,
                lparam,
                refresh_llama_status,
                "llama.cppをインストールしました。",
            );
            ensure_local_llm_profile_if_ready(h);
            LRESULT(0)
        }
        WM_LLAMA_BIN_UPDATE_RESULT => {
            match wparam.0 {
                1 => handle_install_done(
                    h,
                    wparam,
                    lparam,
                    refresh_llama_status,
                    "llama.cppを更新しました。",
                ),
                0 => handle_install_done(h, wparam, lparam, refresh_llama_status, ""),
                // 2=既に最新版 / 3=ユーザーが更新をキャンセル。どちらもエラーではないので
                // ボタン・ステータス表示を元に戻すだけ (SPECv0.5.5)。
                2 => {
                    refresh_llama_status(h);
                    unsafe {
                        MessageBoxW(
                            Some(h),
                            w!("既に最新版です。"),
                            crate::util::display_name_pcwstr(),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                }
                _ => refresh_llama_status(h),
            }
            LRESULT(0)
        }
        WM_LLAMA_MODEL_PROGRESS => {
            let label = unsafe { *Box::from_raw(lparam.0 as *mut String) };
            set_ctl_text(h, IDC_LLAMA_MODEL_STATUS, &label);
            LRESULT(0)
        }
        WM_LLAMA_MODEL_DONE => {
            if wparam.0 == 1 {
                // ダウンロード先(既定の管理下ディレクトリ)のパスをテキストボックスへ明示反映する
                // (SPECv0.5.2追補: 起動時にもこのパスがそのまま使われる)。
                let path = crate::llama_install::model_path();
                set_ctl_text(h, IDC_LLAMA_MODEL_PATH, &path.to_string_lossy());
                auto_save(h, false);
            }
            handle_install_done(
                h,
                wparam,
                lparam,
                refresh_llama_status,
                "Gemma 4 E2Bモデルを導入しました。",
            );
            ensure_local_llm_profile_if_ready(h);
            LRESULT(0)
        }
        WM_LLAMA_SERVER_DONE => {
            handle_install_done(
                h,
                wparam,
                lparam,
                refresh_llama_status,
                "サーバーを起動しました。",
            );
            LRESULT(0)
        }
        WM_LLAMA_MMPROJ_PROGRESS => {
            let label = unsafe { *Box::from_raw(lparam.0 as *mut String) };
            set_ctl_text(h, IDC_LLAMA_MMPROJ_STATUS, &label);
            LRESULT(0)
        }
        WM_LLAMA_MMPROJ_DONE => {
            if wparam.0 == 1 {
                // ダウンロード先(既定の管理下ディレクトリ)のパスをテキストボックスへ明示反映する
                // (SPECv0.5.2追補: 起動時にもこのパスがそのまま使われる)。
                set_ctl_text(
                    h,
                    IDC_LLAMA_MMPROJ_PATH,
                    &crate::llama_install::mmproj_path().to_string_lossy(),
                );
                auto_save(h, false);
            }
            handle_install_done(
                h,
                wparam,
                lparam,
                refresh_llama_status,
                "mmproj(画像入力対応)ファイルを導入しました。",
            );
            LRESULT(0)
        }
        WM_PROF_CONN_RESULT => {
            let (profile_name, msg, models) =
                unsafe { *Box::from_raw(lparam.0 as *mut (String, String, Vec<String>)) };
            unsafe {
                let _ = EnableWindow(
                    windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        Some(h),
                        IDC_PROF_TEST_CONN,
                    )
                    .unwrap_or_default(),
                    true,
                );
            }
            let selected_profile_name = PROFILES.with(|profiles| {
                profiles
                    .borrow()
                    .get(combo_sel(h, IDC_PROF_LIST))
                    .map(|profile| profile.name.clone())
            });
            if selected_profile_name.as_deref() != Some(profile_name.as_str()) {
                return LRESULT(0);
            }
            if wparam.0 == 1 && !models.is_empty() {
                let current = get_ctl_text(h, IDC_PROF_MODEL);
                let api_type = API_TYPE_ORDER
                    [combo_sel(h, IDC_PROF_TYPE).min(API_TYPE_ORDER.len() - 1)]
                .clone();
                refill_model_combo(h, &api_type, &models, &current);
                if current.trim().is_empty() {
                    commit_profile_edit(h);
                }
            }
            set_ctl_text(h, IDC_PROF_CONN_STATUS, &msg);
            LRESULT(0)
        }
        WM_CLOSE => {
            // モードAのプロンプト編集ウィンドウを連動して閉じる (SPECv0.4.7)。
            // 未保存テンプレートの破棄をユーザーがキャンセルしたら設定画面も閉じない。
            if !crate::prompt_edit::close_for_settings() {
                return LRESULT(0);
            }
            CLOSING.with(|f| *f.borrow_mut() = true);
            unsafe {
                let _ = DestroyWindow(h);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            WND.with(|w| *w.borrow_mut() = 0);
            CLOSING.with(|f| *f.borrow_mut() = false);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod key_combo_tests {
    use super::{normalized_second_key, second_key_options};

    #[test]
    fn 第2欄は第1欄の実キーだけを候補から除外する() {
        let options = second_key_options("LCtrl");
        assert!(options.contains(&"なし"));
        assert!(!options.contains(&"LCtrl"));
        assert!(options.contains(&"Ctrl"));
        assert!(options.contains(&"RCtrl"));
    }

    #[test]
    fn 左が無印修飾キーなら右から同系統の左右候補も除外する() {
        for (first, excluded) in [
            ("Ctrl", ["Ctrl", "LCtrl", "RCtrl"]),
            ("Shift", ["Shift", "LShift", "RShift"]),
            ("Alt", ["Alt", "LAlt", "RAlt"]),
            ("Win", ["Win", "LWin", "RWin"]),
        ] {
            let options = second_key_options(first);
            assert!(options.contains(&"なし"));
            assert!(excluded.iter().all(|key| !options.contains(key)));
        }
    }

    #[test]
    fn 第1欄がなしなら第2欄にもなしを残す() {
        let options = second_key_options("なし");
        assert!(options.contains(&"なし"));
        assert_eq!(options.len(), 14);
    }

    #[test]
    fn 第1欄を第2欄と同じ実キーへ変えると第2欄をなしへ戻す() {
        assert_eq!(normalized_second_key("Shift", "Shift"), "なし");
        assert_eq!(normalized_second_key("Shift", "LShift"), "なし");
        assert_eq!(normalized_second_key("Shift", "RShift"), "なし");
        assert_eq!(normalized_second_key("LShift", "RShift"), "RShift");
        assert_eq!(normalized_second_key("なし", "なし"), "なし");
    }
}
