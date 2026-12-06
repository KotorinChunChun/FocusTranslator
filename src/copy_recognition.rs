//! コピー専用のUIA／ローカルOCR。翻訳、外部API、画像ログは使用しない。
use crate::{capture::Captured, config::Config};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    },
};

pub struct Target {
    pub text: String,
    pub rects: Vec<RECT>,
}

pub fn rectangle(a: POINT, b: POINT) -> Option<RECT> {
    let r = RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    };
    (r.right - r.left >= 3 && r.bottom - r.top >= 3).then_some(r)
}

pub fn contains(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

pub fn recognize(
    point: POINT,
    selection: Option<RECT>,
    cfg: &Config,
    engine: &mut Option<OcrEngine>,
) -> Result<Option<Target>, String> {
    let Some((_, ocr_first)) = target_at(point, cfg) else {
        return Ok(None);
    };
    if selection.is_none()
        && !ocr_first
        && let Some((text, rects)) = crate::uia::copy_text_at_point(point.x, point.y)
    {
        return Ok(Some(Target { text, rects }));
    }
    let Some(rect) = intersect(
        selection.unwrap_or_else(|| point_band(point)),
        screen_bounds(),
    ) else {
        return Ok(None);
    };
    let image = screen_image(rect)?;
    recognize_ocr(point, selection, rect, &image, engine)
}

fn recognize_ocr(
    point: POINT,
    selection: Option<RECT>,
    rect: RECT,
    image: &Captured,
    engine: &mut Option<OcrEngine>,
) -> Result<Option<Target>, String> {
    if engine.is_none() {
        *engine = Some(OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| e.to_string())?);
    }
    let ocr = engine.as_ref().unwrap();
    let maximum = OcrEngine::MaxImageDimension().unwrap_or(4096);
    let image = crate::capture::downscale_max(image, maximum);
    let scale_x = (rect.right - rect.left) as f32 / image.width as f32;
    let scale_y = (rect.bottom - rect.top) as f32 / image.height as f32;
    let bytes = CryptographicBuffer::CreateFromByteArray(&image.bgra).map_err(|e| e.to_string())?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &bytes,
        BitmapPixelFormat::Bgra8,
        image.width as i32,
        image.height as i32,
    )
    .map_err(|e| e.to_string())?;
    let result = ocr
        .RecognizeAsync(&bitmap)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    let lines = result.Lines().map_err(|e| e.to_string())?;
    let mut texts = Vec::new();
    let mut rects = Vec::new();
    for i in 0..lines.Size().unwrap_or(0) {
        let line = lines.GetAt(i).map_err(|e| e.to_string())?;
        let text = line.Text().map_err(|e| e.to_string())?.to_string();
        if text.trim().is_empty() {
            continue;
        }
        let words = line.Words().map_err(|e| e.to_string())?;
        let mut bounds: Option<RECT> = None;
        for j in 0..words.Size().unwrap_or(0) {
            let word = words.GetAt(j).map_err(|e| e.to_string())?;
            let r = word.BoundingRect().map_err(|e| e.to_string())?;
            let r = RECT {
                left: rect.left + (r.X * scale_x).floor() as i32,
                top: rect.top + (r.Y * scale_y).floor() as i32,
                right: rect.left + ((r.X + r.Width) * scale_x).ceil() as i32,
                bottom: rect.top + ((r.Y + r.Height) * scale_y).ceil() as i32,
            };
            bounds = Some(match bounds {
                None => r,
                Some(b) => RECT {
                    left: b.left.min(r.left),
                    top: b.top.min(r.top),
                    right: b.right.max(r.right),
                    bottom: b.bottom.max(r.bottom),
                },
            });
        }
        if let Some(bounds) = bounds {
            if selection.is_some() || contains(&bounds, point) {
                texts.push(text);
                rects.push(bounds);
            }
        }
    }
    if texts.is_empty() {
        Ok(None)
    } else {
        Ok(Some(Target {
            text: texts.join("\r\n"),
            rects,
        }))
    }
}

/// カーソル下のUIA画像要素、UIAテキスト、またはOCR行の矩形だけを画像にする。
pub fn recognize_image(
    point: POINT,
    cfg: &Config,
    engine: &mut Option<OcrEngine>,
) -> Result<Option<Captured>, String> {
    let Some((window, ocr_first)) = target_at(point, cfg) else {
        return Ok(None);
    };
    let screen = screen_bounds();
    let window_bounds = crate::capture::window_frame_rect(window);
    let Some(bounds) = intersect(screen, window_bounds) else {
        return Ok(None);
    };

    if !ocr_first {
        let rects = crate::uia::copy_image_rect_at_point(point)
            .map(|rect| vec![rect])
            .or_else(|| crate::uia::copy_text_at_point(point.x, point.y).map(|(_, rects)| rects));
        if let Some(rect) = rects
            .as_deref()
            .and_then(|rects| image_rect(rects, bounds, point))
        {
            if window_at(point) != window {
                return Ok(None);
            }
            return screen_image(rect).map(Some);
        }
    }

    // OCRで使った画像から切り抜き、認識後に別のウィンドウを撮り直さない。
    let Some(rect) = intersect(point_band(point), bounds) else {
        return Ok(None);
    };
    let image = screen_image(rect)?;
    let target = recognize_ocr(point, None, rect, &image, engine)?;
    let Some(crop) = target
        .as_ref()
        .and_then(|hit| image_rect(&hit.rects, rect, point))
    else {
        return Ok(None);
    };
    Ok(crate::capture::crop(
        &image,
        crop.left - rect.left,
        crop.top - rect.top,
        crop.right - crop.left,
        crop.bottom - crop.top,
    ))
}

fn window_at(point: POINT) -> HWND {
    unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) }
}

fn target_at(point: POINT, cfg: &Config) -> Option<(HWND, bool)> {
    let target = window_at(point);
    if target.is_invalid() {
        return None;
    }
    let (exe, _) = crate::util::get_app_context(target);
    let exe = exe.as_deref();
    if exe.is_some_and(|name| cfg.is_disabled_app(name)) {
        return None;
    }
    Some((
        target,
        exe.is_some_and(|name| cfg.is_ocr_priority_app(name)),
    ))
}

fn point_band(point: POINT) -> RECT {
    RECT {
        left: point.x - 600,
        top: point.y - 120,
        right: point.x + 600,
        bottom: point.y + 120,
    }
}

fn intersect(a: RECT, b: RECT) -> Option<RECT> {
    let rect = RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

fn image_rect(rects: &[RECT], bounds: RECT, point: POINT) -> Option<RECT> {
    let rect = rects
        .iter()
        .filter_map(|r| intersect(*r, bounds))
        .reduce(|a, b| RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })?;
    contains(&rect, point).then_some(rect)
}

fn screen_bounds() -> RECT {
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left,
            top,
            right: left + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: top + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

/// 小さな矩形を直接取得する。既存の翻訳用WGC経路のフォールバックは変更しない。
fn screen_image(rect: RECT) -> Result<Captured, String> {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 64_000_000 {
        return Err("キャプチャ範囲が不正です".into());
    }
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err("画面を取得できません".into());
        }
        let memory = CreateCompatibleDC(Some(screen));
        if memory.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return Err("画面の取得領域を作成できません".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        {
            Ok(b) => b,
            Err(e) => {
                let _ = DeleteDC(memory);
                let _ = ReleaseDC(None, screen);
                return Err(e.to_string());
            }
        };
        let old = SelectObject(memory, HGDIOBJ(bitmap.0));
        let copied = BitBlt(
            memory,
            0,
            0,
            w,
            h,
            Some(screen),
            rect.left,
            rect.top,
            SRCCOPY,
        );
        let result = if copied.is_ok() && !bits.is_null() {
            Ok(Captured {
                width: w as u32,
                height: h as u32,
                bgra: std::slice::from_raw_parts(bits as *const u8, w as usize * h as usize * 4)
                    .to_vec(),
            })
        } else {
            Err("画面を取得できません".into())
        };
        let _ = SelectObject(memory, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory);
        let _ = ReleaseDC(None, screen);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instant_copy_image_rejects_blank_and_clips_to_target() {
        let window = RECT {
            left: -40,
            top: 10,
            right: 50,
            bottom: 60,
        };
        let detected = RECT {
            left: -60,
            top: 15,
            right: 45,
            bottom: 70,
        };
        let point = POINT { x: -20, y: 20 };
        assert!(image_rect(&[], window, point).is_none());
        assert!(image_rect(&[detected], window, POINT { x: -50, y: 20 }).is_none());
        let clipped = image_rect(&[detected], window, point).unwrap();
        assert_eq!(
            (clipped.left, clipped.top, clipped.right, clipped.bottom),
            (-40, 15, 45, 60)
        );
    }

    #[test]
    fn text_capture_reverse_drag_and_negative_monitor_coordinates() {
        let r = rectangle(POINT { x: 30, y: 20 }, POINT { x: -100, y: -80 }).unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (-100, -80, 30, 20));
        assert!(contains(&r, POINT { x: -50, y: 0 }));
        assert!(!contains(&r, POINT { x: 30, y: 0 }));
        assert!(rectangle(POINT { x: 0, y: 0 }, POINT { x: 1, y: 100 }).is_none());
    }
}
