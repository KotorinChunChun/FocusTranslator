//! 「その他」の一覧。非アクティブの結果ウィンドウ内で描画し、星はモデルを呼ばずに変更する。
use super::*;
use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_END_ELLIPSIS};

const ROW: i32 = 28;
const STAR: i32 = 34;
const PAD: i32 = 4;
#[derive(Clone, Copy)]
struct Popup {
    group: Group,
    area: RECT,
    first: usize,
    count: usize,
    capacity: usize,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Entry(usize),
    Star(usize),
    Page(bool),
    Outside,
}
impl Popup {
    fn new(group: Group, w: i32, h: i32, x: i32, y: i32, count: usize, first: usize) -> Self {
        let width = 244.min(w - 12);
        let lines = ((h - 20) / ROW).max(2) as usize;
        let capacity = if count > lines { lines - 1 } else { count };
        let height = 2 * PAD + ROW * count.min(lines) as i32;
        let left = x.clamp(6, (w - 6 - width).max(6));
        let top = if y + height + 4 <= h - 6 {
            y + 4
        } else {
            (y - overlay_layout::CHIP_H - 4 - height).max(6)
        };
        Self {
            group,
            area: RECT {
                left,
                top,
                right: left + width,
                bottom: top + height,
            },
            count,
            capacity,
            first: first.min(count - capacity),
        }
    }
    fn hit(&self, x: i32, y: i32) -> Hit {
        let a = self.area;
        if x < a.left + PAD || x >= a.right - PAD || y < a.top + PAD || y >= a.bottom - PAD {
            return Hit::Outside;
        }
        let row = ((y - a.top - PAD) / ROW) as usize;
        if row >= self.capacity {
            return Hit::Page(x >= (a.left + a.right) / 2);
        }
        let index = self.first + row;
        if x >= a.right - PAD - STAR {
            Hit::Star(index)
        } else {
            Hit::Entry(index)
        }
    }
    fn page(&mut self, down: bool) {
        self.first = if down {
            (self.first + self.capacity).min(self.count - self.capacity)
        } else {
            self.first.saturating_sub(self.capacity)
        };
    }
}
thread_local! {
    static POPUP:RefCell<Option<Popup>>=const{RefCell::new(None)};
}
fn popup() -> Option<Popup> {
    POPUP.with(|p| *p.borrow())
}
fn repaint(hwnd: HWND) {
    TOOLTIP_PENDING.with(|t| t.borrow_mut().take());
    TOOLTIP_SHOWN.with(|t| t.borrow_mut().take());
    HOVER_ID.with(|t| t.borrow_mut().take());
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}
pub(super) fn dismiss(hwnd: HWND) -> bool {
    let open = POPUP.with(|p| p.borrow_mut().take().is_some());
    if open {
        repaint(hwnd)
    }
    open
}
fn show(hwnd: HWND, group: Group, first: usize) {
    let next = CONTENT.with(|c| {
        LAYOUT.with(|l| {
            let c = c.borrow();
            let l = l.borrow();
            let count = c.engines[group as usize].len();
            if count == 0 || c.busy || c.edit.is_some() {
                return None;
            }
            l.items.iter().find_map(|item| {
                if let Item::Chip {
                    rect,
                    id,
                    enabled: true,
                    ..
                } = item
                    && *id == group.more()
                {
                    Some(Popup::new(
                        group,
                        l.w,
                        l.h,
                        rect.left,
                        rect.bottom - c.scroll_y,
                        count,
                        first,
                    ))
                } else {
                    None
                }
            })
        })
    });
    POPUP.with(|p| *p.borrow_mut() = next);
    repaint(hwnd);
}
pub(super) fn wheel(hwnd: HWND, down: bool) -> bool {
    let Some(mut p) = popup() else { return false };
    p.page(down);
    POPUP.with(|state| *state.borrow_mut() = Some(p));
    repaint(hwnd);
    true
}
pub(super) fn hover(hwnd: HWND, x: i32, y: i32) -> Option<Option<usize>> {
    let p = popup()?;
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
    Some(match p.hit(x, y) {
        Hit::Entry(i) => Some(p.group.chip(i)),
        _ => None,
    })
}
pub(super) fn click(hwnd: HWND, x: i32, y: i32) -> bool {
    let Some(p) = popup() else {
        if let Some(group) = hit_test_chip(x, y, false).and_then(Group::from_more) {
            show(hwnd, group, 0);
            return true;
        }
        return false;
    };
    match p.hit(x, y) {
        Hit::Page(down) => {
            wheel(hwnd, down);
        }
        Hit::Outside => {
            dismiss(hwnd);
        }
        Hit::Star(i) => {
            if let Some(row) = choice(p.group.chip(i)) {
                crate::app_state::change_view(|v| v.toggle(p.group, row.saved_key()));
                show(hwnd, p.group, p.first);
            }
        }
        Hit::Entry(i) => {
            let id = p.group.chip(i);
            if choice(id).is_some_and(|r| r.available) {
                dismiss(hwnd);
                crate::chip_handler::handle_chip(id);
            }
        }
    }
    true
}

fn fill(dc: HDC, r: &RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(dc, r, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}
fn label(dc: HDC, mut rect: RECT, text: &str, color: u32, center: bool) {
    unsafe {
        SetTextColor(dc, COLORREF(color));
        let mut flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
        if center {
            flags |= DT_CENTER;
        }
        let mut chars: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(dc, &mut chars, &mut rect, flags);
    }
}
pub(super) fn paint(dc: HDC) {
    let Some(p) = popup() else { return };
    let (x, y) = MOUSE_POS.with(|m| *m.borrow());
    let hover = p.hit(x, y);
    let th = overlay_layout::theme();
    let a = p.area;
    fill(dc, &a, th.panel_border);
    fill(
        dc,
        &RECT {
            left: a.left + 1,
            top: a.top + 1,
            right: a.right - 1,
            bottom: a.bottom - 1,
        },
        th.panel_bg,
    );
    let font = overlay_layout::make_font(13, false);
    let old = unsafe { SelectObject(dc, HGDIOBJ(font.0)) };
    let mut r = RECT {
        left: a.left + PAD,
        right: a.right - PAD,
        top: a.top + PAD,
        bottom: a.top + PAD + ROW,
    };
    CONTENT.with(|c| {
        let c = c.borrow();
        for (i, row) in c.engines[p.group as usize]
            .iter()
            .enumerate()
            .skip(p.first)
            .take(p.capacity)
        {
            let name = RECT {
                right: r.right - STAR,
                ..r
            };
            let star = RECT {
                left: name.right,
                ..r
            };
            if hover == Hit::Entry(i) && row.available {
                fill(dc, &name, th.chip_hover)
            }
            if hover == Hit::Star(i) {
                fill(dc, &star, th.chip_hover)
            }
            let color = if row.available {
                th.text
            } else {
                th.chip_disabled
            };
            if row.active {
                label(
                    dc,
                    RECT {
                        right: r.left + 24,
                        ..r
                    },
                    "✓",
                    th.chip_active,
                    true,
                );
            }
            label(
                dc,
                RECT {
                    left: r.left + 25,
                    ..name
                },
                &row.label,
                color,
                false,
            );
            if row.rank.is_some() {
                label(dc, star, "★", th.accent_info, true)
            } else {
                label(dc, star, "☆", th.chip_text, true)
            }
            r.top += ROW;
            r.bottom += ROW;
        }
    });
    if p.count > p.capacity {
        fill(dc, &r, th.chip);
        let mid = (r.left + r.right) / 2;
        label(
            dc,
            RECT { right: mid, ..r },
            "▲ 前へ",
            if p.first == 0 {
                th.chip_disabled
            } else {
                th.text
            },
            true,
        );
        label(
            dc,
            RECT { left: mid, ..r },
            "次へ ▼",
            if p.first + p.capacity == p.count {
                th.chip_disabled
            } else {
                th.text
            },
            true,
        );
    }
    unsafe {
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(font.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn star_and_name_have_distinct_targets_across_pages() {
        let mut p = Popup::new(Group::Ocr, 632, 210, 540, 190, 25, 0);
        assert!(p.area.right <= 632 && p.area.bottom <= 210);
        for _ in 0..6 {
            assert_eq!(
                p.hit(p.area.left + 26, p.area.top + 11),
                Hit::Entry(p.first)
            );
            assert_eq!(
                p.hit(p.area.right - 16, p.area.top + 11),
                Hit::Star(p.first)
            );
            assert_eq!(p.hit(5, 5), Hit::Outside);
            p.page(true);
        }
        assert_eq!(p.first + p.capacity, p.count);
    }
}
