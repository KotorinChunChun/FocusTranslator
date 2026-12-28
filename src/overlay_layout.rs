// オーバーレイのレイアウト計算 (SPEC v0.3 §3)
// OverlayContent からボタン・テキストの配置を計算し、Layout を返す。
// overlay.rs の描画 (paint) とウィンドウ管理から分離して可読性を高める。
use crate::engine;
use crate::engine::choices::{self, Group, INPUT};
use crate::overlay::{
    CHIP_CLIPBOARD, CHIP_CLOSE, CHIP_COPY, CHIP_COPY_INFO, CHIP_COPY_SRC, CHIP_COPY_TR,
    CHIP_COPY_UIA_JSON, CHIP_EDIT_APPLY, CHIP_EDIT_CANCEL, CHIP_EDIT_ERASE, CHIP_EDIT_EXP,
    CHIP_EDIT_LASSO, CHIP_EDIT_RECT, CHIP_EDIT_RESET, CHIP_EDIT_RESTORE_FULL, CHIP_EDIT_SRC,
    CHIP_EDIT_TR, CHIP_EDIT_UNDO, CHIP_EXPLAIN, CHIP_HELP, CHIP_IMAGE, CHIP_OPEN_LOG, CHIP_PIN,
    CHIP_SELECTED_TEXT, CHIP_SETTINGS, CHIP_SWAP_LANG, CHIP_TOGGLE_TR, CHIP_UIA_NODE_BASE,
    EditTool, OverlayContent,
};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK, DeleteObject, DrawTextW, GetDC,
    GetMonitorInfoW, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    ReleaseDC, SelectObject,
};

/// オーバーレイの配色一式。config.overlay_theme ("system" | "light" | "dark") に応じて
/// apply_theme() で THEME_DARK / THEME_LIGHT を切り替える。色値は COLORREF (0x00BBGGRR)。
#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: u32,
    pub border: u32,
    /// 本文テキスト (アプリ名行・UIA/OCR結果・訳文) は背景と最大コントラストにする (SPECv0.4 §6)
    pub text: u32,
    pub status: u32,
    pub chip: u32,
    pub chip_active: u32,
    /// ホバー中のチップ背景色 (chip より明るいグレー。フォーカス可視化用)
    pub chip_hover: u32,
    /// ホバー中のアクティブチップ背景色 (chip_active より明るい同系色)
    pub chip_active_hover: u32,
    pub chip_text: u32,
    /// アクティブなチップ (chip_active/chip_active_hover 背景) の文字色。
    /// chip_active の橙背景は明背景でも読みやすいよう、両テーマ共通で白系にする。
    pub chip_active_text: u32,
    pub chip_disabled: u32,
    pub label: u32,
    pub panel_bg: u32,
    pub panel_border: u32,
    pub accent_info: u32,
    pub accent_tr: u32,
    pub accent_explain: u32,
    pub uia_badge: u32,
    pub close_hover: u32,
}

/// ダークテーマ (従来配色)
const THEME_DARK: Theme = Theme {
    bg: 0x00221E1C,
    border: 0x00524A46,
    text: 0x00FFFFFF,
    status: 0x0050C8FF,
    chip: 0x003F3833,
    chip_active: 0x00D28C3C,
    chip_hover: 0x00554C44,
    chip_active_hover: 0x00E6A356,
    chip_text: 0x00E8E4E0,
    chip_active_text: 0x00FFFFFF,
    chip_disabled: 0x00787068,
    label: 0x00908A84,
    panel_bg: 0x002B2723,
    panel_border: 0x00423C37,
    accent_info: 0x0050B4FF,
    accent_tr: 0x00C850DC,
    // 元の紫 (0x00FF5082) は暗背景で沈んで読みづらかったため、輝度の高いラベンダーへ調整。
    accent_explain: 0x00FFA8D8,
    uia_badge: 0x0080D0A0,
    close_hover: 0x003C3CD6,
};

/// ライトテーマ: ダークと同じ色相構成を明背景向けに調整する。
/// 背景は温かみのある白、カードは純白、本文は濃色。テキストとして使うアクセント色
/// (status / label / accent_info / accent_explain / uia_badge) は白地で読めるよう暗めに補正する。
const THEME_LIGHT: Theme = Theme {
    bg: 0x00F7F4F1,
    border: 0x00BFB8B3,
    text: 0x00201C1A,
    status: 0x002C6E8C,
    chip: 0x00E9E4DF,
    chip_active: 0x00D28C3C,
    chip_hover: 0x00D9D2CB,
    chip_active_hover: 0x00E6A356,
    chip_text: 0x003B3531,
    chip_active_text: 0x00FFFFFF,
    chip_disabled: 0x00ABA49E,
    label: 0x00706962,
    panel_bg: 0x00FFFFFF,
    panel_border: 0x00D9D3CE,
    accent_info: 0x0032709E,
    accent_tr: 0x00903A9E,
    // ダーク側と同じ色相 (ラベンダー) を白背景向けの明度に調整。
    accent_explain: 0x00C45A8E,
    uia_badge: 0x00467258,
    close_hover: 0x00A8A8E8,
};

thread_local! {
    static THEME_IS_LIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 現在のテーマ (オーバーレイのレイアウト計算・描画から参照する)
pub fn theme() -> &'static Theme {
    if THEME_IS_LIGHT.with(|c| c.get()) {
        &THEME_LIGHT
    } else {
        &THEME_DARK
    }
}

/// 設定値 ("system" | "light" | "dark") から現在テーマを確定する。
/// "system" は Windows のアプリモード (AppsUseLightTheme) に追従する。
/// テーマが実際に切り替わったときのみ true を返す (呼び出し側の再描画判定用)。
pub fn apply_theme(mode: &str) -> bool {
    let light = match mode {
        "light" => true,
        "dark" => false,
        _ => crate::util::system_apps_light_theme(),
    };
    THEME_IS_LIGHT.with(|c| {
        let changed = c.get() != light;
        c.set(light);
        changed
    })
}

pub const PAD: i32 = 12;
pub const PANEL_MARGIN: i32 = 6;
pub const PANEL_RADIUS: i32 = 8;
pub const ACCENT_W: i32 = 4;
pub const MAXW: i32 = 620;

// フォントサイズ (統一スケール)
pub const FONT_INFO: i32 = 11;
pub const FONT_CHIP: i32 = 12;
pub const FONT_HEADING: i32 = 13;
pub const FONT_BODY: i32 = 17;

pub const CHIP_H: i32 = 24;
pub const CLOSE_SIZE: i32 = 20;

pub enum Item {
    Text {
        rect: RECT,
        text: String,
        size: i32,
        color: u32,
        bold: bool,
        mono: bool,
    },
    Chip {
        rect: RECT,
        label: String,
        id: usize,
        active: bool,
        enabled: bool,
    },
}

/// ブロック(カード)の背景。見出し・本文より下のレイヤーに描画される。
pub struct Panel {
    pub rect: RECT,
    pub accent: u32,
}

pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub content_h: i32,
    pub items: Vec<Item>,
    pub panels: Vec<Panel>,
    /// 画像編集モードのプレビュー描画矩形とスケール (元画像ピクセル→画面座標の倍率)
    pub edit_preview: Option<(RECT, f32)>,
}

/// 編集プレビューの最大表示サイズ (縦横比維持で収める。拡大はしない。SPECv0.4 §2.2)
const EDIT_PREVIEW_MAX_W: i32 = 480;
const EDIT_PREVIEW_MAX_H: i32 = 460;

pub use crate::ui_helpers::make_font;

pub fn measure(hdc: HDC, text: &str, size: i32, bold: bool, maxw: i32) -> (i32, i32) {
    measure_font(hdc, text, size, bold, false, maxw)
}

/// measure() の等幅フォント版 (解説Markdownのコードブロック用。SPECv0.5.2追補)
fn measure_font(hdc: HDC, text: &str, size: i32, bold: bool, mono: bool, maxw: i32) -> (i32, i32) {
    unsafe {
        let font = if mono {
            crate::ui_helpers::make_mono_font(size, bold)
        } else {
            make_font(size, bold)
        };
        let old = SelectObject(hdc, HGDIOBJ(font.0));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            wide.push(' ' as u16);
        }
        let mut r = RECT {
            left: 0,
            top: 0,
            right: maxw,
            bottom: 0,
        };
        DrawTextW(
            hdc,
            &mut wide,
            &mut r,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(font.0));
        (r.right - r.left, r.bottom - r.top)
    }
}

fn measure_single_line(hdc: HDC, text: &str, size: i32, bold: bool) -> (i32, i32) {
    unsafe {
        let font = make_font(size, bold);
        let old = SelectObject(hdc, HGDIOBJ(font.0));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            wide.push(' ' as u16);
        }
        let mut rect = RECT::default();
        DrawTextW(
            hdc,
            &mut wide,
            &mut rect,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(font.0));
        (rect.right - rect.left, rect.bottom - rect.top)
    }
}

/// 1行テキストを指定幅へ収め、超過分を末尾の省略記号へ置き換える。
fn ellipsize_single_line(
    hdc: HDC,
    text: &str,
    size: i32,
    bold: bool,
    max_width: i32,
) -> (String, i32, i32) {
    let (full_width, height) = measure_single_line(hdc, text, size, bold);
    if full_width <= max_width {
        return (text.to_string(), full_width, height);
    }

    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = format!("{}…", chars[..mid].iter().collect::<String>());
        if measure_single_line(hdc, &candidate, size, bold).0 <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let fitted = format!("{}…", chars[..low].iter().collect::<String>());
    let (width, fitted_height) = measure_single_line(hdc, &fitted, size, bold);
    (fitted, width.min(max_width), fitted_height)
}

pub fn compute_layout(hwnd: HWND, content: &OverlayContent) -> Layout {
    unsafe {
        let thm = theme();
        let hdc = GetDC(Some(hwnd));
        let mut items: Vec<Item> = Vec::new();
        let mut panel_spans: Vec<(i32, i32, u32)> = Vec::new();
        let mut y = PAD;
        let mut need_w = 240i32;
        // 翻訳結果ブロックの言語反転ボタン (ラベル, 幅, 見出しY)。最終幅の確定後に右端へ置く。
        let mut swap_btn: Option<(String, i32, i32)> = None;
        // 【アプリケーション】行の右端ボタン (キャプチャ画像幅(0なら無し), 選択中の文字列幅, 上端Y)。
        let mut app_row_cap_btn: Option<(i32, i32, i32)> = None;

        if content.error_only {
            let msg = match &content.status {
                Some(s) if !s.is_empty() => {
                    format!(
                        "{} - {}",
                        crate::util::app_short_name(content.boss_guard),
                        s
                    )
                }
                _ => crate::util::app_short_name(content.boss_guard).to_string(),
            };
            let (tw, th) = measure(hdc, &msg, FONT_HEADING, false, MAXW);
            items.push(Item::Text {
                rect: RECT {
                    left: PAD,
                    top: y,
                    right: PAD + tw + 4,
                    bottom: y + th,
                },
                text: msg,
                size: FONT_HEADING,
                color: thm.status,
                bold: false,
                mono: false,
            });
            y += th + PAD;
            need_w = need_w.max(tw + PAD * 2 + 4);
            let _ = ReleaseDC(Some(hwnd), hdc);
            return Layout {
                w: need_w.min(MAXW + PAD * 2),
                h: y,
                content_h: y,
                items,
                panels: Vec::new(),
                edit_preview: None,
            };
        }

        // 見出し行を配置する。見出し文字は左寄せ、チップは右端に寄せて配置する。
        // 戻り値は行の高さ。
        let heading_row = |items: &mut Vec<Item>,
                           y: i32,
                           text: &str,
                           color: u32,
                           chips: &[(&str, usize, bool)],
                           need_w: &mut i32|
         -> i32 {
            // チップ全体の幅を計算
            let mut chips_w = 0;
            let mut chip_sizes = Vec::new();
            for (lab, _, _) in chips {
                let (cw, _) = measure(hdc, lab, FONT_CHIP, false, 200);
                let w = cw + 16;
                chip_sizes.push(w);
                chips_w += w + 6;
            }

            // 長いモデル名でも切り替え・コピー・編集のボタンに重ねない。
            let (title, hw, hh) = if chips.iter().any(|(_, id, _)| *id == CHIP_COPY_TR) {
                ellipsize_single_line(hdc, text, FONT_HEADING, false, (MAXW - chips_w - 8).max(0))
            } else {
                let (w, h) = measure(hdc, text, FONT_HEADING, false, MAXW);
                (text.to_string(), w, h)
            };
            items.push(Item::Text {
                rect: RECT {
                    left: PAD,
                    top: y,
                    right: PAD + hw + 4,
                    bottom: y + hh,
                },
                text: title,
                size: FONT_HEADING,
                color,
                bold: false,
                mono: false,
            });

            // 右端(MAXW + PAD)から逆算して配置
            let mut x = MAXW + PAD - chips_w;
            let row_h = hh.max(CLOSE_SIZE);
            for (i, (lab, id, enabled)) in chips.iter().enumerate() {
                let w = chip_sizes[i];
                items.push(Item::Chip {
                    rect: RECT {
                        left: x,
                        top: y - 1,
                        right: x + w,
                        bottom: y - 1 + CLOSE_SIZE,
                    },
                    label: lab.to_string(),
                    id: *id,
                    active: false,
                    enabled: *enabled,
                });
                x += w + 6;
            }
            *need_w = (*need_w).max(MAXW + PAD);
            row_h
        };

        // 行末の反転・編集ボタンの領域を先に確保。長い候補も元のIDのまま折り返す。
        let chip_row =
            |items: &mut Vec<Item>, y: &mut i32, group: Group, reserve: i32, need_w: &mut i32| {
                let rows = &content.engines[group as usize];
                let mut x = PAD;
                let right = PAD + MAXW - reserve;
                let mut place = |label: String, id: usize, active: bool, enabled: bool| {
                    let (label, cw, _) = ellipsize_single_line(hdc, &label, FONT_CHIP, active, 200);
                    let width = cw + 20;
                    if x > PAD && x + width > right {
                        x = PAD;
                        *y += CHIP_H + 5;
                    }
                    items.push(Item::Chip {
                        rect: RECT {
                            left: x,
                            top: *y,
                            right: x + width,
                            bottom: *y + CHIP_H,
                        },
                        label,
                        id,
                        active,
                        enabled,
                    });
                    x += width + 6;
                };
                for i in choices::visible(rows, content.all) {
                    let r = &rows[i];
                    let badge = if r.active {
                        "✓ "
                    } else if r.rank.is_some() {
                        "★ "
                    } else {
                        ""
                    };
                    place(
                        format!("{badge}{}", r.label),
                        group.chip(i),
                        r.active,
                        r.available,
                    );
                }
                if !content.all {
                    place("その他 ▾".into(), group.more(), false, !rows.is_empty());
                }
                *need_w = (*need_w).max(MAXW + 2 * PAD);
                *y += CHIP_H + 6;
            };

        // システムメッセージ行 (テキスト ＋ 右端に[使い方][設定][ログを開く])
        // アプリ名 (APP_SHORT_NAME) を常時タイトルとして表示し、状態メッセージがあれば
        // 「なにこれ？ - キャプチャしました。」のように続けて表示する。
        // 進行中メッセージ(末尾が「…」)はドットをアニメーションし、エラー等はそのまま出す。
        let mut msg_part = String::new();
        if let Some(s) = &content.status {
            let is_progress = s.ends_with('…');
            msg_part = s.clone();
            if is_progress {
                let millis = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                let count = (millis / 300) % 4;
                msg_part = msg_part.replace("…", "");
                msg_part.push_str(&".".repeat(count as usize));
            }
        }

        if let Some(b) = &content.badge {
            if !msg_part.is_empty() {
                msg_part.push_str("  ");
            }
            msg_part.push_str(&format!("[{}]", b));
        }

        let mut sys_disp = crate::util::app_short_name(content.boss_guard).to_string();
        if !msg_part.is_empty() {
            sys_disp.push_str(" - ");
            sys_disp.push_str(&msg_part);
        }

        // ボタンの幅計算
        let (help_cw, _) = measure(hdc, "使い方", FONT_CHIP, false, 200);
        let help_w = help_cw + 20;
        let (set_cw, _) = measure(hdc, "設定", FONT_CHIP, false, 200);
        let set_w = set_cw + 20;
        let (log_cw, _) = measure(hdc, "ログを開く", FONT_CHIP, false, 200);
        let log_w = log_cw + 20;
        let sys_btns_w = help_w + 6 + set_w + 6 + log_w;
        // 名前付き3ボタンに加え、ピン・閉じるボタンと全間隔、右余白まで予約する。
        // 最終幅から逆算した help_left と同じ境界になるため、表示文がボタンへ重ならない。
        let sys_fixed_controls_w = sys_btns_w + 6 + CLOSE_SIZE + 4 + CLOSE_SIZE + 6;
        let max_window_w = MAXW + PAD * 2;
        let sys_text_max_w = (max_window_w - PAD - 10 - sys_fixed_controls_w).max(0);

        // テキストはシステム行を1行に保ち、ボタン群の手前で省略する。
        let row_h = CHIP_H;
        let mut sys_text_h = 0;
        let mut sys_text_w = 0;
        if !sys_disp.is_empty() {
            let (fitted, tw, th) =
                ellipsize_single_line(hdc, &sys_disp, FONT_HEADING, false, sys_text_max_w);
            sys_text_w = tw;
            sys_text_h = th;
            let text_y = y + (row_h.max(th) - th) / 2;
            items.push(Item::Text {
                rect: RECT {
                    left: PAD,
                    top: text_y,
                    right: PAD + tw,
                    bottom: text_y + th,
                },
                text: fitted,
                size: FONT_HEADING,
                color: thm.status,
                bold: false,
                mono: false,
            });
        }
        let sys_row_h = row_h.max(sys_text_h);
        // システムメッセージ行の右端ボタン (使い方・設定・ログを開く幅, 上端Y)。
        let sys_msg_btns = Some((help_w, set_w, log_w, y + (sys_row_h - CHIP_H) / 2));
        need_w = need_w.max(PAD + sys_text_w + 10 + sys_fixed_controls_w);
        y += sys_row_h + 8;

        let compact = !content.display.source && !content.display.explanation;
        let retained = content.retained;
        if content.edit.is_none() {
            let mut left = PAD;
            let mut command = |label: &str, id, active, width| {
                items.push(Item::Chip {
                    rect: RECT {
                        left,
                        top: y,
                        right: left + width,
                        bottom: y + CHIP_H,
                    },
                    label: label.into(),
                    id,
                    active,
                    enabled: true,
                });
                left += width + 6;
            };
            if content.running {
                command("停止", crate::overlay::CHIP_STOP, true, 64);
            } else if content.can_monitor && !content.tr_pending && !content.ocr_pending {
                command("継続翻訳を開始", crate::overlay::CHIP_START, false, 122);
            }
            command("表示 ▾", crate::overlay::CHIP_DISPLAY, false, 68);
            if compact
                && content
                    .translation
                    .as_ref()
                    .is_some_and(|t| !t.trim().is_empty())
            {
                command("コピー", CHIP_COPY_TR, false, 72);
                if let Some(label) = content.toggle_label {
                    command(label, CHIP_TOGGLE_TR, false, 72);
                }
            }
            y += CHIP_H + 6;
            need_w = need_w.max(left + PAD);
        }
        // 【入力内容】: 対象アプリ情報 + UIAパスノードボタン + OCR対象画像ボタン。コピーは見出しラベルの左端。
        // クリップボードに取り込める内容があれば「コピー中の内容」ボタンのため表示する (SPECv0.5.4 §20)
        if !retained
            && !compact
            && (!content.app_title.is_empty()
                || content.has_image
                || !content.uia_nodes.is_empty()
                || content.selected_text.is_some()
                || content.clipboard_kind != crate::util::ClipboardKind::None)
        {
            let block_start = y;
            if !content.expanded && content.edit.is_none() {
                let app = if content.app_exe.is_empty() {
                    &content.app_title
                } else {
                    &content.app_exe
                };
                let node = content
                    .uia_nodes
                    .last()
                    .map(|n| n.label.as_str())
                    .unwrap_or("");
                let summary = [app.as_str(), node]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("  ›  ");
                let label = "▸ 入力内容";
                let (cw, _) = measure_single_line(hdc, label, FONT_CHIP, false);
                let end = PAD + cw + 20;
                items.push(Item::Chip {
                    rect: RECT {
                        left: PAD,
                        top: y,
                        right: end,
                        bottom: y + CHIP_H,
                    },
                    label: label.into(),
                    id: INPUT,
                    active: false,
                    enabled: true,
                });
                let (text, _, _) =
                    ellipsize_single_line(hdc, &summary, FONT_INFO, false, MAXW - end - 10);
                items.push(Item::Text {
                    rect: RECT {
                        left: end + 10,
                        top: y + 4,
                        right: PAD + MAXW,
                        bottom: y + CHIP_H,
                    },
                    text,
                    size: FONT_INFO,
                    color: thm.chip_text,
                    bold: false,
                    mono: false,
                });
                need_w = need_w.max(MAXW + PAD * 2);
                y += CHIP_H;
            } else {
                // UIAノード詳細JSONがあるとき (=UIA経路) は、アプリ情報コピーの隣に
                // 詳細コピーボタンを並べる (SPECv0.5.4 §7)。
                let mut info_chips: Vec<(&str, usize, bool)> = if content.uia_json.is_empty() {
                    vec![("📋", CHIP_COPY_INFO, true)]
                } else {
                    vec![
                        ("📋", CHIP_COPY_INFO, true),
                        ("詳細📋", CHIP_COPY_UIA_JSON, true),
                    ]
                };
                if content.edit.is_none() {
                    info_chips.insert(0, ("▴ 折りたたむ", INPUT, true));
                }
                let hh = heading_row(
                    &mut items,
                    y,
                    "入力内容",
                    thm.accent_info,
                    &info_chips,
                    &mut need_w,
                );
                y += hh + 4;

                // 【アプリケーション】行
                if !content.app_title.is_empty() {
                    let cap_w = if content.has_image {
                        let (cw, _) = measure(hdc, "キャプチャ画像", FONT_CHIP, false, 200);
                        cw + 20
                    } else {
                        0
                    };
                    let (sel_cw, _) = measure(hdc, "選択中の文字列", FONT_CHIP, false, 200);
                    let sel_w = sel_cw + 20;
                    // 「コピー中の内容」ボタン分の幅も確保する (SPECv0.5.4 §20)
                    let (clip_cw, _) = measure(hdc, "コピー中の内容", FONT_CHIP, false, 200);
                    let clip_w = clip_cw + 20;
                    let btns_w = clip_w + 6 + sel_w + 6 + if cap_w > 0 { cap_w + 6 } else { 0 };
                    let reserve = btns_w + 12 + CLOSE_SIZE * 2 + 14;
                    let avail = (MAXW - reserve).max(80);
                    // 実行ファイル名を先に、続けてウィンドウタイトルを同じ行に併記する (SPECv0.5.4 §9)。
                    let body = if content.app_exe.is_empty() {
                        content.app_title.clone()
                    } else {
                        format!("{}　{}", content.app_exe, content.app_title)
                    };
                    let base = "アプリケーション：";
                    let mut info = format!("{base}{body}");
                    let (mut tw, th) = measure(hdc, &info, FONT_INFO, false, 4000);
                    if tw > avail {
                        let budget = ((avail as f32 / tw.max(1) as f32)
                            * body.chars().count() as f32)
                            as usize;
                        info = format!(
                            "{base}{}",
                            crate::util::truncate_chars(&body, budget.max(4))
                        );
                        let (tw2, _) = measure(hdc, &info, FONT_INFO, false, 4000);
                        tw = tw2;
                    }
                    let row_h = th.max(CHIP_H);
                    let text_y = y + (row_h - th) / 2;
                    items.push(Item::Text {
                        rect: RECT {
                            left: PAD,
                            top: text_y,
                            right: PAD + tw + 4,
                            bottom: text_y + th,
                        },
                        text: info,
                        size: FONT_INFO,
                        color: thm.text,
                        bold: false,
                        mono: false,
                    });
                    app_row_cap_btn = Some((cap_w, sel_w, y));
                    need_w = need_w.max(PAD + tw + 12 + btns_w + PANEL_MARGIN + 6);
                    y += row_h + 4;
                }

                // UIAパスの各ノードをボタン化。ネストが深く1行に収まらない場合は
                // ウィンドウ幅(MAXW)を広げず複数行に折り返す (SPECv0.4.8追補)。
                if !content.uia_nodes.is_empty() {
                    let mut x = PAD;
                    let mut max_x = PAD;
                    for (i, node) in content.uia_nodes.iter().enumerate() {
                        let node_text = node.text.trim();
                        let has_text = !node_text.is_empty();
                        let lab = if has_text {
                            crate::util::truncate_chars(node_text, 10)
                        } else {
                            node.label.clone()
                        };
                        let (cw, _) = measure(hdc, &lab, FONT_CHIP, false, 600);
                        let chip_w = cw + 18;

                        let sep = "＞";
                        let (sep_w, sep_h) = measure(hdc, sep, FONT_CHIP, false, 40);
                        let needs_sep = i > 0;
                        let item_w = chip_w + if needs_sep { sep_w + 6 } else { 0 };

                        // 行末に収まらなければ次行へ折り返す。行頭の「＞」は描画しない。
                        if x > PAD && x + item_w > PAD + MAXW {
                            x = PAD;
                            y += CHIP_H + 6;
                        }

                        if needs_sep && x > PAD {
                            let sy = y + (CHIP_H - sep_h) / 2;
                            items.push(Item::Text {
                                rect: RECT {
                                    left: x,
                                    top: sy,
                                    right: x + sep_w,
                                    bottom: sy + sep_h,
                                },
                                text: sep.to_string(),
                                size: FONT_CHIP,
                                color: thm.label,
                                bold: false,
                                mono: false,
                            });
                            x += sep_w + 6;
                        }

                        items.push(Item::Chip {
                            rect: RECT {
                                left: x,
                                top: y,
                                right: x + chip_w,
                                bottom: y + CHIP_H,
                            },
                            label: lab,
                            id: CHIP_UIA_NODE_BASE + i,
                            active: has_text && node_text == content.source.trim(),
                            enabled: has_text,
                        });
                        x += chip_w + 6;
                        max_x = max_x.max(x);
                    }
                    need_w = need_w.max((max_x + PAD - 6).min(MAXW + PAD));
                    y += CHIP_H + 6;
                }

                // アプリ名が無い場合のフォールバック
                if content.app_title.is_empty()
                    && (content.has_image
                        || content.selected_text.is_some()
                        || content.clipboard_kind != crate::util::ClipboardKind::None)
                {
                    let mut x = PAD;
                    let has_selection = content
                        .selected_text
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty());
                    // 「コピー中の内容」を左端に置く (SPECv0.5.4 §20)。内容が無ければグレーアウト。
                    {
                        let lab = "コピー中の内容";
                        let (cw, _) = measure(hdc, lab, FONT_CHIP, false, 200);
                        let chip_w = cw + 20;
                        items.push(Item::Chip {
                            rect: RECT {
                                left: x,
                                top: y,
                                right: x + chip_w,
                                bottom: y + CHIP_H,
                            },
                            label: lab.to_string(),
                            id: CHIP_CLIPBOARD,
                            active: false,
                            enabled: content.clipboard_kind != crate::util::ClipboardKind::None
                                && !content.busy,
                        });
                        x += chip_w + 6;
                    }
                    if content.selected_text.is_some() {
                        let lab = "選択中の文字列";
                        let (cw, _) = measure(hdc, lab, FONT_CHIP, false, 200);
                        let chip_w = cw + 20;
                        items.push(Item::Chip {
                            rect: RECT {
                                left: x,
                                top: y,
                                right: x + chip_w,
                                bottom: y + CHIP_H,
                            },
                            label: lab.to_string(),
                            id: CHIP_SELECTED_TEXT,
                            active: has_selection
                                && content.selected_text.as_deref().map(str::trim)
                                    == Some(content.source.trim()),
                            enabled: has_selection && !content.busy,
                        });
                        x += chip_w + 6;
                    }
                    if content.has_image {
                        let lab = "キャプチャ画像";
                        let (cw, _) = measure(hdc, lab, FONT_CHIP, false, 200);
                        items.push(Item::Chip {
                            rect: RECT {
                                left: x,
                                top: y,
                                right: x + cw + 20,
                                bottom: y + CHIP_H,
                            },
                            label: lab.to_string(),
                            id: CHIP_IMAGE,
                            active: content.edit.is_some(),
                            enabled: true,
                        });
                    }
                    y += CHIP_H + 4;
                }
            }
            y += 4;
            panel_spans.push((block_start, y, thm.accent_info));
            y += 6;
        }

        // 【OCR結果】(UIA経路の場合はOCRを行わないため専用の見出しにする): コピーは左端
        // 原文が空でも、保持画像がある(=直近のOCRが失敗しただけ)ならブロック自体は表示し続け、
        // OCRエンジン切替チップで再試行できるようにする (SPECv0.5.2追補)。
        // 再認識中もブロックを消さず「読み取り中…」を出す (SPECv0.5.4 §6)。
        if content.display.source
            && (!content.source.is_empty() || content.has_image || content.ocr_pending)
        {
            let block_start = y;
            let heading = if !retained && !content.via_clipboard && !content.via_uia {
                "原文".into()
            } else if content.via_clipboard {
                // クリップボードのテキスト取り込みはOCRを経ていない (SPECv0.5.4 §20)
                "【取り込み結果 (クリップボード)】".to_string()
            } else if content.via_uia {
                "【画面読み取り結果 (UIA取得)】".to_string()
            } else {
                format!("【OCR結果 ({})】", engine::ocr_label(&content.cur_ocr))
            };
            // OCR結果もUIA取得結果も同じ配色にする (取得経路による区別は見出し文言のみで示す)
            let heading_color = thm.uia_badge;
            let hh = heading_row(
                &mut items,
                y,
                &heading,
                heading_color,
                &[
                    ("📋", CHIP_COPY_SRC, true),
                    ("✏️", CHIP_EDIT_SRC, !retained),
                ],
                &mut need_w,
            );
            y += hh + 4;

            // 再認識中は古い原文の代わりに処理中メッセージを出す (SPECv0.5.4 §6)
            let (ocr_body, ocr_color) = if content.ocr_pending {
                ("読み取り中…".to_string(), thm.status)
            } else {
                (content.source.clone(), thm.text)
            };
            let (sw, sh) = measure(hdc, &ocr_body, FONT_BODY, false, MAXW);
            let text_h = sh.max(24);
            let rect = RECT {
                left: PAD,
                top: y,
                right: PAD + MAXW,
                bottom: y + text_h,
            };
            items.push(Item::Text {
                rect,
                text: ocr_body,
                size: FONT_BODY,
                color: ocr_color,
                bold: false,
                mono: false,
            });
            y += text_h + 6;
            need_w = need_w.max(sw + PAD * 2 + 4);

            // UIA経路はOCRを行っていないため、どのOCRエンジンもアクティブ表示にしない
            if !retained {
                chip_row(&mut items, &mut y, Group::Ocr, 0, &mut need_w);
            }
            let accent = thm.uia_badge;
            panel_spans.push((block_start, y, accent));
            y += 6;
        }

        // 【翻訳結果】またはステータス: コピーは左端、言語反転は右端(後で配置)。
        // 翻訳中もブロックを消さず「翻訳中…」を出す (SPECv0.5.4 §6)。
        let waiting = content.tr_pending
            && content
                .translation
                .as_deref()
                .is_none_or(|text| text.trim().is_empty());
        let translation_body: Option<String> = if waiting {
            Some("翻訳中…".to_string())
        } else {
            content.translation.clone()
        };
        if content.display.translation
            && let Some(t) = &translation_body
        {
            let block_start = y;
            if !compact
                && !retained
                && content.translation_heading.is_none()
                && !content.source_lang.is_empty()
            {
                let lang = |code: &str| match code {
                    "ja" => "日本語".to_owned(),
                    "en" => "英語".to_owned(),
                    _ => code.to_owned(),
                };
                let lab = format!(
                    "{} ⇄ {}",
                    lang(&content.source_lang),
                    lang(&content.target_lang)
                );
                let (cw, _) = measure(hdc, &lab, FONT_CHIP, false, 200);
                need_w = need_w.max(PAD + 200 + cw + 18 + PANEL_MARGIN + 6);
                swap_btn = Some((lab, cw + 18, 0)); // y will be updated later
            }
            let heading = if let Some(title) = &content.translation_heading {
                format!("【{title}】")
            } else if !retained {
                "翻訳結果".to_owned()
            } else if content.cur_tr == "llm" {
                if let Some(detail) = &content.tr_engine_detail {
                    format!("【翻訳結果(LLM:{})】", detail)
                } else {
                    format!("【翻訳結果 ({})】", engine::tr_label(&content.cur_tr))
                }
            } else {
                format!("【翻訳結果 ({})】", engine::tr_label(&content.cur_tr))
            };
            let mut actions = vec![
                ("📋", CHIP_COPY_TR, !t.trim().is_empty()),
                ("✏️", CHIP_EDIT_TR, !retained),
            ];
            if let Some(label) = content.toggle_label {
                actions.push((label, CHIP_TOGGLE_TR, true));
            }
            if !compact {
                let hh = heading_row(
                    &mut items,
                    y,
                    &heading,
                    thm.accent_tr,
                    &actions,
                    &mut need_w,
                );
                y += hh + 4;
            }

            let tr_size = if compact || retained {
                FONT_BODY
            } else {
                FONT_BODY + 2
            };
            let emphasize = !compact && !waiting && !retained;
            let (tw, th) = measure(hdc, t, tr_size, emphasize, MAXW);
            let text_h = th.max(24);
            let rect = RECT {
                left: PAD,
                top: y,
                right: PAD + MAXW,
                bottom: y + text_h,
            };
            items.push(Item::Text {
                rect,
                text: t.clone(),
                size: tr_size,
                color: if waiting { thm.status } else { thm.text },
                bold: emphasize,
                mono: false,
            });
            y += text_h + 8;
            need_w = need_w.max(tw + PAD * 2 + 4);

            if !compact && !retained {
                let reserve = swap_btn.as_ref().map_or(0, |(_, bw, _)| bw + 8);
                chip_row(&mut items, &mut y, Group::Translate, reserve, &mut need_w);
                if let Some((_, _, ref mut by)) = swap_btn {
                    *by = y - CHIP_H - 3;
                }
            }
            panel_spans.push((block_start, y, thm.accent_tr));
            y += 6;
        }

        // 【解説】ブロック
        if content.display.explanation {
            let block_start = y;
            let heading = if !retained {
                "解説".to_owned()
            } else if content.explanation.is_some() {
                if content.explain_engine.is_empty() {
                    "【解説結果】".to_string()
                } else {
                    format!("【解説結果 ({})】", content.explain_engine)
                }
            } else {
                "【解説】".to_string()
            };

            let copy_btns: &[(&str, usize, bool)] = &[
                ("📋", CHIP_COPY, content.explanation.is_some()),
                ("✏️", CHIP_EDIT_EXP, !retained),
            ];

            let hh = heading_row(
                &mut items,
                y,
                &heading,
                thm.accent_explain,
                copy_btns,
                &mut need_w,
            );
            y += hh + 4;

            if content.explaining || (retained && content.explanation.is_none()) {
                let message = if content.explaining {
                    "解説を取得中…"
                } else if !content.display.auto {
                    "自動解説はオフです"
                } else if !content.running {
                    "解説なし"
                } else if content.source.is_empty() {
                    "文字待ち"
                } else {
                    "解説を取得中…"
                };
                let (tw, th) = measure(hdc, message, FONT_HEADING, false, MAXW);
                items.push(Item::Text {
                    rect: RECT {
                        left: PAD,
                        top: y,
                        right: PAD + MAXW,
                        bottom: y + th,
                    },
                    text: message.to_string(),
                    size: FONT_HEADING,
                    color: thm.status,
                    bold: false,
                    mono: false,
                });
                y += th + 8;
                need_w = need_w.max(tw + PAD * 2 + 4);
            } else if let Some(expl) = &content.explanation {
                // Markdownをブロック単位で解析し、見出し/箇条書き/コードブロック/強調段落/水平線を
                // それぞれのスタイルで描画する (SPECv0.5.2追補)。コピーは常にMarkdown原文を扱う。
                for b in crate::markdown::parse(expl) {
                    match b.kind {
                        crate::markdown::BlockKind::Rule => {
                            let text = "─".repeat(40);
                            let (tw, th) = measure(hdc, &text, FONT_INFO, false, MAXW);
                            items.push(Item::Text {
                                rect: RECT {
                                    left: PAD,
                                    top: y,
                                    right: PAD + MAXW,
                                    bottom: y + th,
                                },
                                text,
                                size: FONT_INFO,
                                color: thm.panel_border,
                                bold: false,
                                mono: false,
                            });
                            y += th + 6;
                            need_w = need_w.max(tw + PAD * 2 + 4);
                        }
                        crate::markdown::BlockKind::Heading(level) => {
                            let size = match level {
                                1 => FONT_BODY + 4,
                                2 => FONT_BODY + 2,
                                _ => FONT_BODY,
                            };
                            let (tw, th) = measure(hdc, &b.text, size, true, MAXW);
                            items.push(Item::Text {
                                rect: RECT {
                                    left: PAD,
                                    top: y,
                                    right: PAD + MAXW,
                                    bottom: y + th,
                                },
                                text: b.text,
                                size,
                                color: thm.text,
                                bold: true,
                                mono: false,
                            });
                            y += th + 6;
                            need_w = need_w.max(tw + PAD * 2 + 4);
                        }
                        crate::markdown::BlockKind::ListItem { depth } => {
                            let indent = PAD + (depth as i32) * 16;
                            let item_maxw = (MAXW - (depth as i32) * 16).max(80);
                            let (tw, th) = measure(hdc, &b.text, FONT_BODY, b.bold, item_maxw);
                            let text_h = th.max(20);
                            items.push(Item::Text {
                                rect: RECT {
                                    left: indent,
                                    top: y,
                                    right: indent + item_maxw,
                                    bottom: y + text_h,
                                },
                                text: b.text,
                                size: FONT_BODY,
                                color: thm.text,
                                bold: b.bold,
                                mono: false,
                            });
                            y += text_h + 4;
                            need_w = need_w.max(indent + tw + PAD + 4);
                        }
                        crate::markdown::BlockKind::CodeBlock => {
                            let indent = PAD + 8;
                            let code_maxw = MAXW - 8;
                            let (tw, th) =
                                measure_font(hdc, &b.text, FONT_INFO, false, true, code_maxw);
                            let text_h = th.max(16);
                            items.push(Item::Text {
                                rect: RECT {
                                    left: indent,
                                    top: y,
                                    right: indent + code_maxw,
                                    bottom: y + text_h,
                                },
                                text: b.text,
                                size: FONT_INFO,
                                color: thm.label,
                                bold: false,
                                mono: true,
                            });
                            y += text_h + 8;
                            need_w = need_w.max(indent + tw + PAD + 4);
                        }
                        crate::markdown::BlockKind::Table => {
                            // 桁揃え済みの簡易表を等幅フォントで描画する (SPECv0.5.4 §5)。
                            let indent = PAD + 8;
                            let table_maxw = MAXW - 8;
                            let (tw, th) =
                                measure_font(hdc, &b.text, FONT_INFO, false, true, table_maxw);
                            let text_h = th.max(16);
                            items.push(Item::Text {
                                rect: RECT {
                                    left: indent,
                                    top: y,
                                    right: indent + table_maxw,
                                    bottom: y + text_h,
                                },
                                text: b.text,
                                size: FONT_INFO,
                                color: thm.text,
                                bold: false,
                                mono: true,
                            });
                            y += text_h + 8;
                            need_w = need_w.max(indent + tw + PAD + 4);
                        }
                        crate::markdown::BlockKind::Paragraph => {
                            let (tw, th) = measure(hdc, &b.text, FONT_BODY, b.bold, MAXW);
                            let text_h = th.max(20);
                            items.push(Item::Text {
                                rect: RECT {
                                    left: PAD,
                                    top: y,
                                    right: PAD + MAXW,
                                    bottom: y + text_h,
                                },
                                text: b.text,
                                size: FONT_BODY,
                                color: thm.text,
                                bold: b.bold,
                                mono: false,
                            });
                            y += text_h + 8;
                            need_w = need_w.max(tw + PAD * 2 + 4);
                        }
                    }
                }
            }

            // 解説チップ: OCR/翻訳と同様、呼び出し可能なLLMプロファイル1つにつき1ボタン (SPECv0.5.2追補)。
            // クリックしたプロファイルの既定解説プロンプトをそのまま送信する。
            if !retained {
                {
                    let lab = "プロンプトを編集";
                    let (cw, _) = measure_single_line(hdc, lab, FONT_CHIP, false);
                    let w = cw + 20;
                    chip_row(&mut items, &mut y, Group::Explain, w + 8, &mut need_w);
                    let explain_chip_y = y - CHIP_H - 6;
                    let right = PAD + MAXW;
                    items.push(Item::Chip {
                        rect: RECT {
                            left: right - w,
                            top: explain_chip_y,
                            right,
                            bottom: explain_chip_y + CHIP_H,
                        },
                        label: lab.to_string(),
                        id: CHIP_EXPLAIN,
                        active: false,
                        enabled: true,
                    });
                    need_w = need_w.max(MAXW + PAD);
                }
            }
            panel_spans.push((block_start, y, thm.accent_explain));
            y += 6;
        }

        let w = need_w.min(MAXW + PAD * 2);

        // 処理中は閉じる以外の全チップを無効化 (ウィンドウ全体のロック)
        if content.busy {
            for item in &mut items {
                if let Item::Chip { id, enabled, .. } = item
                    && *id != CHIP_CLOSE
                {
                    *enabled = false;
                }
            }
        }

        // 画像編集中はOCR/翻訳エンジン切替・解説・言語反転・UIAノード・テキスト編集を禁止する
        // (編集セッションと再認識が衝突しUIが操作不能になるのを防ぐ)。
        // 編集用チップ(CHIP_EDIT_*)はこの後に追加されるため影響しない。
        if content.edit.is_some() {
            for item in &mut items {
                if let Item::Chip { id, enabled, .. } = item {
                    let forbidden = Group::decode(*id).is_some()
                        || Group::from_more(*id).is_some()
                        || matches!(
                            *id,
                            CHIP_EXPLAIN
                                | CHIP_SWAP_LANG
                                | CHIP_EDIT_SRC
                                | CHIP_EDIT_TR
                                | CHIP_TOGGLE_TR
                                | CHIP_EDIT_EXP
                                | CHIP_SELECTED_TEXT
                        )
                        || *id >= CHIP_UIA_NODE_BASE;
                    if forbidden {
                        *enabled = false;
                    }
                }
            }
        }

        // 右上角: システムメッセージ行と同じ行に [設定] [ログを開く] [📌] [✕] を右寄せで配置する。
        let ty_base = sys_msg_btns.map(|(_, _, _, y)| y).unwrap_or(6);
        let ty_close = ty_base + (CHIP_H - CLOSE_SIZE) / 2;

        let close_right = w - 6;
        let close_left = close_right - CLOSE_SIZE;
        let pin_right = close_left - 4;
        let pin_left = pin_right - CLOSE_SIZE;

        items.push(Item::Chip {
            rect: RECT {
                left: pin_left,
                top: ty_close,
                right: pin_right,
                bottom: ty_close + CLOSE_SIZE,
            },
            label: "📌".to_string(),
            id: CHIP_PIN,
            active: content.pinned,
            enabled: !content.busy && !content.running,
        });
        items.push(Item::Chip {
            rect: RECT {
                left: close_left,
                top: ty_close,
                right: close_right,
                bottom: ty_close + CLOSE_SIZE,
            },
            label: "✕".to_string(),
            id: CHIP_CLOSE,
            active: false,
            enabled: true,
        });

        // 翻訳結果ブロックの右上に言語反転ボタン
        if let Some((lab, bw, hy)) = swap_btn {
            let right = w - PANEL_MARGIN - 6;
            let left = right - bw;
            items.push(Item::Chip {
                rect: RECT {
                    left,
                    top: hy - 1,
                    right,
                    bottom: hy - 1 + CLOSE_SIZE,
                },
                label: lab,
                id: CHIP_SWAP_LANG,
                active: false,
                enabled: !content.busy && content.edit.is_none(),
            });
        }

        // システムメッセージ行の右端に [使い方][設定][ログを開く] を配置する。
        if let Some((help_w, set_w, log_w, ty)) = sys_msg_btns {
            let log_right = pin_left - 6;
            let log_left = log_right - log_w;
            // [設定][ログを開く] は処理中でも常に押せる。別ウィンドウを開くだけで
            // 進行中の応答待ちと衝突しないため (SPECv0.5.4 §4)。
            items.push(Item::Chip {
                rect: RECT {
                    left: log_left,
                    top: ty,
                    right: log_right,
                    bottom: ty + CHIP_H,
                },
                label: "ログを開く".to_string(),
                id: CHIP_OPEN_LOG,
                active: false,
                enabled: true,
            });
            let set_right = log_left - 6;
            let set_left = set_right - set_w;
            items.push(Item::Chip {
                rect: RECT {
                    left: set_left,
                    top: ty,
                    right: set_right,
                    bottom: ty + CHIP_H,
                },
                label: "設定".to_string(),
                id: CHIP_SETTINGS,
                active: false,
                enabled: true,
            });
            let help_right = set_left - 6;
            let help_left = help_right - help_w;
            items.push(Item::Chip {
                rect: RECT {
                    left: help_left,
                    top: ty,
                    right: help_right,
                    bottom: ty + CHIP_H,
                },
                label: "使い方".to_string(),
                id: CHIP_HELP,
                active: false,
                enabled: true,
            });
        }

        // 【アプリケーション】行の右端に [選択中の文字列][キャプチャ画像] を配置する
        // (キャプチャ画像が右端、選択中の文字列がその左)。
        if let Some((cap_w, sel_w, ty)) = app_row_cap_btn {
            let mut right_edge = w - PANEL_MARGIN - 6;
            if cap_w > 0 {
                let cap_left = right_edge - cap_w;
                items.push(Item::Chip {
                    rect: RECT {
                        left: cap_left,
                        top: ty,
                        right: right_edge,
                        bottom: ty + CHIP_H,
                    },
                    label: "キャプチャ画像".to_string(),
                    id: CHIP_IMAGE,
                    active: content.edit.is_some(),
                    enabled: !content.busy,
                });
                right_edge = cap_left - 6;
            }
            let sel_left = right_edge - sel_w;
            let has_selection = content
                .selected_text
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            items.push(Item::Chip {
                rect: RECT {
                    left: sel_left,
                    top: ty,
                    right: right_edge,
                    bottom: ty + CHIP_H,
                },
                label: "選択中の文字列".to_string(),
                id: CHIP_SELECTED_TEXT,
                active: has_selection
                    && content.selected_text.as_deref().map(str::trim)
                        == Some(content.source.trim()),
                enabled: has_selection && !content.busy,
            });
            // 「選択中の文字列」の左に「コピー中の内容」を置く (SPECv0.5.4 §20)。
            // クリップボードにテキスト/画像が無ければグレーアウトする。
            let (clip_cw2, _) = measure(hdc, "コピー中の内容", FONT_CHIP, false, 200);
            let clip_w2 = clip_cw2 + 20;
            let clip_right = sel_left - 6;
            items.push(Item::Chip {
                rect: RECT {
                    left: clip_right - clip_w2,
                    top: ty,
                    right: clip_right,
                    bottom: ty + CHIP_H,
                },
                label: "コピー中の内容".to_string(),
                id: CHIP_CLIPBOARD,
                active: false,
                enabled: content.clipboard_kind != crate::util::ClipboardKind::None
                    && !content.busy,
            });
        }

        // ブロック(カード)の背景
        let panels: Vec<Panel> = panel_spans
            .iter()
            .map(|(top, bottom, accent)| Panel {
                rect: RECT {
                    left: PANEL_MARGIN,
                    top: top - 6,
                    right: w - PANEL_MARGIN,
                    bottom: bottom - 2,
                },
                accent: *accent,
            })
            .collect();

        let display_h = y.min(800);

        // 画像編集パネル (SPECv0.4 §1-§4 + 追補): 既存コンテンツの右側に追加表示する。
        // ウィンドウ拡張 (§2.1) ・縮小表示 (§2.2) ・矩形/投げ輪トリミング用チップ (§3) に加え、
        // マウスホイールでの拡大表示に応じてウィンドウをモニタのワークエリアいっぱいまで広げる。
        let mut total_w = w;
        let mut total_h = display_h;
        let mut edit_preview: Option<(RECT, f32)> = None;
        if let Some(info) = &content.edit {
            let iw = (info.img_w.max(1)) as f32;
            let ih = (info.img_h.max(1)) as f32;

            // アンカー位置のモニタのワークエリアから、プレビューに使える最大サイズを動的に求める
            // (固定480x460ではなく、実際の画面サイズいっぱいまでウィンドウを拡張できるようにする)
            let (max_pw, max_ph) = {
                let pt = POINT {
                    x: content.anchor.0,
                    y: content.anchor.1,
                };
                let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let _ = GetMonitorInfoW(hmon, &mut mi);
                let wa = mi.rcWork;
                let screen_w = wa.right - wa.left;
                let screen_h = wa.bottom - wa.top;
                let mw = screen_w - w - PANEL_MARGIN * 2 - 10 - PAD * 2;
                let mh = screen_h - PAD * 2 - (CHIP_H + 8) - (CHIP_H + PAD) - 10;
                (
                    mw.clamp(EDIT_PREVIEW_MAX_W, 4000),
                    mh.clamp(EDIT_PREVIEW_MAX_H, 4000),
                )
            };

            // 基準スケール: 拡大はせず(zoom=1.0時)最大サイズに収める。ズーム倍率を掛けた上で、
            // 最大サイズ(=モニタのワークエリアから求めた上限)を超えないようクランプする。
            let base_fit = (max_pw as f32 / iw).min(max_ph as f32 / ih).min(1.0);
            let hard_max = (max_pw as f32 / iw).min(max_ph as f32 / ih);
            let scale = (base_fit * info.zoom).clamp(base_fit * 0.2, hard_max.max(base_fit));
            let pw = ((iw * scale).round() as i32).max(40);
            let ph = ((ih * scale).round() as i32).max(40);

            let panel_left = w + PANEL_MARGIN * 2 + 10;
            let mut ey = PAD;
            let mut edit_max_x = panel_left;

            // ツール+選択操作チップ (矩形/投げ輪/選択解除/選択範囲を残す/選択範囲を消す)
            let mut ex = panel_left;
            let selection_enabled = info.has_selection && !content.busy;
            let tools: [(&str, usize, bool, bool); 5] = [
                (
                    "矩形",
                    CHIP_EDIT_RECT,
                    info.tool == EditTool::Rect,
                    !content.busy,
                ),
                (
                    "投げ輪",
                    CHIP_EDIT_LASSO,
                    info.tool == EditTool::Lasso,
                    !content.busy,
                ),
                ("選択解除", CHIP_EDIT_RESET, false, !content.busy),
                ("選択範囲を残す", CHIP_EDIT_APPLY, false, selection_enabled),
                ("選択範囲を消す", CHIP_EDIT_ERASE, false, selection_enabled),
            ];
            for (lab, id, active, enabled) in tools {
                let (cw, _) = measure(hdc, lab, FONT_CHIP, false, 200);
                let cwid = cw + 18;
                items.push(Item::Chip {
                    rect: RECT {
                        left: ex,
                        top: ey,
                        right: ex + cwid,
                        bottom: ey + CHIP_H,
                    },
                    label: lab.to_string(),
                    id,
                    active,
                    enabled,
                });
                ex += cwid + 6;
            }
            edit_max_x = edit_max_x.max(ex - 6 + PAD);
            ey += CHIP_H + 8;

            // 画像プレビュー (縦横比維持。ズーム未操作時は拡大しない。ホイールで拡大縮小できる)
            let preview_rect = RECT {
                left: panel_left,
                top: ey,
                right: panel_left + pw,
                bottom: ey + ph,
            };
            edit_preview = Some((preview_rect, scale));
            edit_max_x = edit_max_x.max(preview_rect.right + PAD);
            ey += ph + 10;

            // 全体画像の復元/元に戻す/編集終了
            let undo_enabled = info.has_undo && !content.busy;
            let mut ax = panel_left;
            let mut acts: Vec<(&str, usize, bool)> = Vec::with_capacity(3);
            if info.has_full {
                acts.push(("全体画像の復元", CHIP_EDIT_RESTORE_FULL, !content.busy));
            }
            acts.push(("元に戻す", CHIP_EDIT_UNDO, undo_enabled));
            acts.push(("編集終了", CHIP_EDIT_CANCEL, !content.busy));
            for (lab, id, enabled) in acts {
                let (cw, _) = measure(hdc, lab, FONT_CHIP, false, 200);
                let cwid = cw + 18;
                items.push(Item::Chip {
                    rect: RECT {
                        left: ax,
                        top: ey,
                        right: ax + cwid,
                        bottom: ey + CHIP_H,
                    },
                    label: lab.to_string(),
                    id,
                    active: false,
                    enabled,
                });
                ax += cwid + 6;
            }
            edit_max_x = edit_max_x.max(ax - 6 + PAD);
            ey += CHIP_H + PAD;

            total_w = edit_max_x;
            total_h = total_h.max(ey);
        }

        let _ = ReleaseDC(Some(hwnd), hdc);
        Layout {
            w: total_w,
            h: total_h,
            content_h: y,
            items,
            panels,
            edit_preview,
        }
    }
}
