//! 「1. 操作」のキー一覧と設定タブ。既存コントロールの通知先は設定ウィンドウのまま。
use crate::copy_shortcuts::{Action, Binding, Bindings, Handling, Side, key_display, primary_keys};
use crate::ui_helpers::{
    check_get, check_set, checkbox, combo, combo_sel, ctl, get_dlg_item, label, set_ctl_text,
};
use crate::util::to_wide;
use std::cell::RefCell;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetKeyboardLayout, HKL};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR, w};

pub const PAGE_TOP: i32 = 38;
pub const TAB: i32 = 201;
pub const RESET: i32 = 202;
pub const APPLY: i32 = 203;
pub const STATUS: i32 = 204;
const FIRST_ROW: i32 = 400;
const FIELDS: i32 = 8;
const SIDES: [&str; 5] = ["不要", "左", "右", "左|右", "左&右"];

#[derive(Default)]
struct Pages {
    operation: Vec<HWND>,
    remaining: Vec<HWND>,
    error: bool,
}

thread_local! {
    static PAGES: RefCell<Pages> = RefCell::new(Pages::default());
}

pub fn tabs(h: HWND, instance: HINSTANCE, width: i32) {
    let init = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_TAB_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&init);
    }
    let tabs = ctl(
        h,
        instance,
        WC_TABCONTROLW,
        "",
        WS_TABSTOP,
        10,
        8,
        width - 20,
        27,
        TAB,
    );
    for (index, title) in ["1. 操作", "その他の設定"].into_iter().enumerate() {
        let mut title = to_wide(title);
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: PWSTR(title.as_mut_ptr()),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                tabs,
                TCM_INSERTITEMW,
                Some(WPARAM(index)),
                Some(LPARAM((&raw const item) as isize)),
            );
        }
    }
}

pub fn children(h: HWND) -> Vec<HWND> {
    struct Listing {
        parent: HWND,
        handles: Vec<HWND>,
    }
    unsafe extern "system" fn add(child: HWND, param: LPARAM) -> BOOL {
        let listing = unsafe { &mut *(param.0 as *mut Listing) };
        if unsafe { GetParent(child) }.ok() == Some(listing.parent) {
            listing.handles.push(child);
        }
        BOOL(1)
    }
    let mut listing = Listing {
        parent: h,
        handles: Vec::new(),
    };
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(add), LPARAM((&raw mut listing) as isize));
    }
    listing.handles
}

pub fn register_pages(h: HWND, operation: Vec<HWND>, remaining: Vec<HWND>) {
    let tab = get_dlg_item(h, TAB);
    PAGES.with(|pages| {
        *pages.borrow_mut() = Pages {
            operation: operation
                .into_iter()
                .filter(|&child| child != tab)
                .collect(),
            remaining,
            error: false,
        };
    });
}

pub fn select_page(h: HWND) {
    let tab = get_dlg_item(h, TAB);
    let first = unsafe { SendMessageW(tab, TCM_GETCURSEL, None, None).0 } != 1;
    let (operation, remaining) = PAGES.with(|pages| {
        let pages = pages.borrow();
        (pages.operation.clone(), pages.remaining.clone())
    });
    let (show, hide) = if first {
        (operation, remaining)
    } else {
        (remaining, operation)
    };
    unsafe {
        for control in hide {
            let _ = ShowWindow(control, SW_HIDE);
        }
        for control in show {
            let _ = ShowWindow(control, SW_SHOW);
        }
        // 既存のフッターは両タブで維持し、操作専用ボタンは操作タブに表示する。
        for id in [APPLY, RESET] {
            let _ = ShowWindow(get_dlg_item(h, id), if first { SW_SHOW } else { SW_HIDE });
        }
        // 非表示になった編集欄にフォーカスを残さない。
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(tab));
    }
}

pub fn tab_changed(param: LPARAM) -> bool {
    if param.0 == 0 {
        return false;
    }
    let header = unsafe { &*(param.0 as *const NMHDR) };
    header.idFrom == TAB as usize && header.code == TCN_SELCHANGE
}

pub fn set_apply_enabled(h: HWND, enabled: bool) {
    unsafe {
        let _ = EnableWindow(get_dlg_item(h, APPLY), enabled);
    }
}

pub fn status(h: HWND, message: &str, error: bool) {
    PAGES.with(|pages| pages.borrow_mut().error = error);
    set_ctl_text(h, STATUS, message);
}

pub fn status_is_error() -> bool {
    PAGES.with(|pages| pages.borrow().error)
}

pub fn clear() {
    PAGES.with(|pages| *pages.borrow_mut() = Pages::default());
}

fn row(index: usize) -> i32 {
    FIRST_ROW + index as i32 * FIELDS
}

pub fn build(h: HWND, instance: HINSTANCE) {
    let x = |column| 301 + column * 111;
    for (index, title) in ["Ctrl", "Shift", "Alt", "Windows", "キー", "モード"]
        .into_iter()
        .enumerate()
    {
        label(h, instance, title, x(index as i32), PAGE_TOP + 12, 100);
    }
    let tip = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP),
            0,
            0,
            0,
            0,
            Some(h),
            None,
            Some(instance),
            None,
        )
        .unwrap_or_default()
    };
    for (index, action) in Action::ALL.into_iter().enumerate() {
        let y = PAGE_TOP + 33 + index as i32 * 30 + if index >= 3 { 12 } else { 0 };
        if index == 3 {
            ctl(
                h,
                instance,
                w!("STATIC"),
                "",
                WINDOW_STYLE(0x10),
                22,
                y - 10,
                944,
                2,
                0,
            );
        }
        let id = row(index);
        label(h, instance, action.label(), 22, y + 3, 203);
        checkbox(h, instance, "有効", 230, y + 2, 62, id);
        for column in 0..6 {
            let field = combo(h, instance, x(column), y, 105, id + column + 1);
            if column == 4 {
                crate::ui_helpers::combo_set_dropped_width(field, 176);
            }
            let text = match column {
                4 if action.is_hold() => w!("「なし」を選ぶと修飾キーだけで操作できます。"),
                4 => w!("主キーを「なし」にすると割り当てを無効にします。"),
                5 => w!("共存は他のアプリへキーを渡し、上書きは主キーを抑止します。"),
                _ => w!("左|右は少なくとも片方、左&右は左右同時です。"),
            };
            if !tip.is_invalid() {
                let info = TTTOOLINFOW {
                    cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                    hwnd: h,
                    uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                    uId: field.0 as usize,
                    lpszText: PWSTR(text.0.cast_mut()),
                    ..Default::default()
                };
                unsafe {
                    SendMessageW(
                        tip,
                        TTM_ADDTOOLW,
                        None,
                        Some(LPARAM((&raw const info) as isize)),
                    );
                }
            }
        }
    }
}

fn write_main_keys(h: HWND, field: i32, binding: Binding) {
    let combo = get_dlg_item(h, field);
    crate::ui_helpers::combo_reset_content(combo);
    let foreground = unsafe { GetForegroundWindow() };
    let thread = unsafe { GetWindowThreadProcessId(foreground, None) };
    let layout = unsafe { GetKeyboardLayout(thread) };
    for key in primary_keys() {
        add_main_key(combo, key, 0, layout);
    }
    if binding.second_key != 0 {
        add_main_key(combo, binding.key, binding.second_key, layout);
    }
    let encoded = usize::from(binding.key) | (usize::from(binding.second_key) << 16);
    let index = if binding.second_key != 0 {
        primary_keys().count()
    } else {
        primary_keys()
            .position(|key| usize::from(key) == encoded)
            .unwrap_or(0)
    };
    crate::ui_helpers::combo_set_sel(combo, index);
}

fn add_main_key(combo: HWND, key: u16, second: u16, layout: HKL) {
    let mut name = key_display(key, layout).unwrap_or_default();
    if second != 0 {
        name.push('+');
        name.push_str(&key_display(second, layout).unwrap_or_default());
    }
    let wide = to_wide(&name);
    unsafe {
        let position = SendMessageW(
            combo,
            CB_ADDSTRING,
            None,
            Some(LPARAM(wide.as_ptr() as isize)),
        )
        .0;
        if position >= 0 {
            let data = u32::from(key) | (u32::from(second) << 16);
            SendMessageW(
                combo,
                CB_SETITEMDATA,
                Some(WPARAM(position as usize)),
                Some(LPARAM(data as isize)),
            );
        }
    }
}

fn read_main_key(h: HWND, id: i32) -> (u16, u16) {
    let combo = get_dlg_item(h, id);
    let data =
        unsafe { SendMessageW(combo, CB_GETITEMDATA, Some(WPARAM(combo_sel(h, id))), None).0 };
    if data < 0 {
        return (0, 0);
    }
    (data as u16, (data >> 16) as u16)
}

pub fn populate(h: HWND, values: Bindings) {
    for (index, action) in Action::ALL.into_iter().enumerate() {
        let id = row(index);
        let binding = values.get(action);
        check_set(h, id, binding.enabled);
        for (column, side) in binding.modifiers.iter().enumerate() {
            crate::ui_helpers::combo_fill(h, id + 1 + column as i32, &SIDES, *side as usize);
        }
        write_main_keys(h, id + 5, binding);
        crate::ui_helpers::combo_fill(
            h,
            id + 6,
            &["共存", "上書き"],
            (binding.handling == Handling::Override) as usize,
        );
        refresh_row(h, index);
    }
}

pub fn read(h: HWND) -> Bindings {
    let mut result = Bindings::default();
    for (index, action) in Action::ALL.into_iter().enumerate() {
        let id = row(index);
        let (key, second_key) = read_main_key(h, id + 5);
        result.set(
            action,
            Binding {
                enabled: check_get(h, id),
                key,
                second_key,
                modifiers: std::array::from_fn(|column| {
                    Side::ALL[combo_sel(h, id + 1 + column as i32).min(4)]
                }),
                handling: if combo_sel(h, id + 6) == 1 {
                    Handling::Override
                } else {
                    Handling::Coexist
                },
            },
        );
    }
    result
}

fn refresh_row(h: HWND, index: usize) {
    let id = row(index);
    let enabled = check_get(h, id);
    let fixed_mode = Action::ALL[index].is_hold() && read_main_key(h, id + 5).0 == 0;
    if fixed_mode {
        crate::ui_helpers::combo_select(h, id + 6, 0);
    }
    for column in 1..=6 {
        unsafe {
            let _ = EnableWindow(
                get_dlg_item(h, id + column),
                enabled && !(fixed_mode && column == 6),
            );
        }
    }
}

pub fn command(h: HWND, id: i32, notification: u32) -> Option<bool> {
    if !(FIRST_ROW..FIRST_ROW + FIELDS * Action::ALL.len() as i32).contains(&id) {
        return None;
    }
    let index = ((id - FIRST_ROW) / FIELDS) as usize;
    let column = id - row(index);
    if (column == 0 && notification == 0) || (column != 0 && notification == CBN_SELCHANGE) {
        if column == 5 && !Action::ALL[index].is_hold() && read_main_key(h, id).0 == 0 {
            check_set(h, row(index), false);
        }
        refresh_row(h, index);
        return Some(true);
    }
    Some(false)
}
