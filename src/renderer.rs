use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_GAMMA_2_2, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::native::{primary_screen, virtual_screen};
use crate::state::{to_persian, AppState, HitTarget, ViewMode, PRESETS};

pub const SETUP_LOGICAL_W: f32 = 460.0;
pub const SETUP_LOGICAL_H: f32 = 580.0;
pub const WIDGET_LOGICAL_W: f32 = 296.0;
pub const WIDGET_LOGICAL_H: f32 = 196.0;

#[derive(Debug, Clone, Copy)]
pub struct HitBox {
    pub target: HitTarget,
    pub rect: D2D_RECT_F,
}

const fn rgba(hex_rgb: u32, a: f32) -> D2D1_COLOR_F {
    let r = ((hex_rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex_rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex_rgb & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a }
}

const fn argb(hex_argb: u32) -> D2D1_COLOR_F {
    let a = ((hex_argb >> 24) & 0xFF) as f32 / 255.0;
    let r = ((hex_argb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex_argb >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex_argb & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a }
}

pub struct Renderer {
    _d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    rt: ID2D1DCRenderTarget,
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    buf_w: i32,
    buf_h: i32,
}

impl Renderer {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = d2d_factory.CreateDCRenderTarget(&props)?;

            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);
            let _ = ReleaseDC(None, screen_dc);

            Ok(Self {
                _d2d_factory: d2d_factory,
                dwrite_factory,
                rt,
                mem_dc,
                hbmp: HBITMAP::default(),
                old_bmp: HGDIOBJ::default(),
                buf_w: 0,
                buf_h: 0,
            })
        }
    }

    fn ensure_surface(&mut self, phys_w: i32, phys_h: i32) -> Result<()> {
        if self.buf_w == phys_w && self.buf_h == phys_h && !self.hbmp.0.is_null() {
            return Ok(());
        }

        unsafe {
            if !self.old_bmp.0.is_null() {
                SelectObject(self.mem_dc, self.old_bmp);
                self.old_bmp = HGDIOBJ::default();
            }
            if !self.hbmp.0.is_null() {
                let _ = DeleteObject(self.hbmp);
                self.hbmp = HBITMAP::default();
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: phys_w,
                    biHeight: -phys_h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old_bmp = SelectObject(self.mem_dc, hbmp);

            self.hbmp = hbmp;
            self.old_bmp = old_bmp;
            self.buf_w = phys_w;
            self.buf_h = phys_h;

            let rect = RECT {
                left: 0,
                top: 0,
                right: phys_w,
                bottom: phys_h,
            };
            self.rt.BindDC(self.mem_dc, &rect)?;
        }
        Ok(())
    }

    fn brush(&self, color: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.rt.CreateSolidColorBrush(&color, None) }
    }

    fn text_format(
        &self,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        rtl: bool,
        align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
    ) -> Result<IDWriteTextFormat> {
        unsafe {
            let fmt = self.dwrite_factory.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("fa-IR"),
            )?;
            fmt.SetReadingDirection(if rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            })?;
            fmt.SetTextAlignment(align)?;
            fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            Ok(fmt)
        }
    }

    fn text_layout(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS)> {
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self
                .dwrite_factory
                .CreateTextLayout(&wide, fmt, max_w, max_h)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics))
        }
    }

    fn draw_text(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: D2D_RECT_F,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let brush = self.brush(color)?;
            self.rt.DrawText(
                &wide,
                fmt,
                &rect,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }

    fn draw_soft_shadow(
        &self,
        card: D2D_RECT_F,
        radius: f32,
        blur: f32,
        depth: f32,
        opacity: f32,
    ) -> Result<()> {
        let steps = 14;
        for i in (1..=steps).rev() {
            let t = i as f32 / steps as f32;
            let expand = blur * 0.55 * t;
            let alpha = opacity * 0.14 * (-2.8 * t * t).exp();
            if alpha <= 0.002 {
                continue;
            }
            let rrect = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: card.left - expand,
                    top: card.top - expand + depth * (0.4 + 0.6 * t),
                    right: card.right + expand,
                    bottom: card.bottom + expand + depth * (0.4 + 0.6 * t),
                },
                radiusX: radius + expand * 0.6,
                radiusY: radius + expand * 0.6,
            };
            let brush = self.brush(D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: alpha,
            })?;
            unsafe {
                self.rt.FillRoundedRectangle(&rrect, &brush);
            }
        }
        Ok(())
    }

    fn fill_rounded_rect(
        &self,
        rect: D2D_RECT_F,
        radius: f32,
        fill: D2D1_COLOR_F,
        stroke: Option<(D2D1_COLOR_F, f32)>,
    ) -> Result<()> {
        let rrect = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            let fill_brush = self.brush(fill)?;
            self.rt.FillRoundedRectangle(&rrect, &fill_brush);
            if let Some((stroke_color, width)) = stroke {
                let stroke_brush = self.brush(stroke_color)?;
                self.rt
                    .DrawRoundedRectangle(&rrect, &stroke_brush, width, None);
            }
        }
        Ok(())
    }

    fn draw_cycle_dots(
        &self,
        cycles: u32,
        current_cycle: u32,
        accent: D2D1_COLOR_F,
        center_y: f32,
        right_edge: Option<f32>,
        center_x: Option<f32>,
        base_size: f32,
        base_gap: f32,
        max_total_width: Option<f32>,
    ) -> Result<()> {
        if cycles == 0 {
            return Ok(());
        }
        let mut size = base_size;
        let mut gap = base_gap;
        if let Some(max_w) = max_total_width {
            let needed = cycles as f32 * size + (cycles.saturating_sub(1)) as f32 * gap;
            if needed > max_w && needed > 0.0 {
                let scale = max_w / needed;
                size = (size * scale).max(3.5);
                gap = (gap * scale).max(1.5);
            }
        }
        let total_w = cycles as f32 * size + (cycles.saturating_sub(1)) as f32 * gap;
        let start_x = if let Some(cx) = center_x {
            cx - total_w * 0.5
        } else if let Some(re) = right_edge {
            re - total_w
        } else {
            0.0
        };

        let idle = argb(0x33FFFFFF);
        // RTL order: dot 1 is rightmost, dot N is leftmost (matches WPF StackPanel FlowDirection=RightToLeft)
        for i in 0..cycles {
            let cycle_num = i + 1;
            let x = start_x + (cycles - 1 - i) as f32 * (size + gap) + size * 0.5;
            let mut color = if cycle_num <= current_cycle {
                accent
            } else {
                idle
            };
            if cycle_num < current_cycle {
                color.a *= 0.55;
            }
            let brush = self.brush(color)?;
            unsafe {
                self.rt.FillEllipse(
                    &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x, y: center_y },
                        radiusX: size * 0.5,
                        radiusY: size * 0.5,
                    },
                    &brush,
                );
            }
        }
        Ok(())
    }

    pub fn render_and_present(
        &mut self,
        hwnd: HWND,
        win_x: i32,
        win_y: i32,
        phys_w: i32,
        phys_h: i32,
        dpi: f32,
        state: &AppState,
    ) -> Result<Vec<HitBox>> {
        self.ensure_surface(phys_w, phys_h)?;
        let scale = dpi / 96.0;
        let logical_w = phys_w as f32 / scale;
        let logical_h = phys_h as f32 / scale;

        let mut hits = Vec::new();

        unsafe {
            self.rt.SetDpi(dpi, dpi);
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let draw_res = match state.view {
                ViewMode::Setup => self.draw_setup(state, &mut hits),
                ViewMode::Work => self.draw_work(state, &mut hits),
                ViewMode::Rest => self.draw_rest(state, logical_w, logical_h, scale),
            };

            let end_res = self.rt.EndDraw(None, None);
            draw_res?;
            end_res?;

            let dst_pt = POINT { x: win_x, y: win_y };
            let size = SIZE {
                cx: phys_w,
                cy: phys_h,
            };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                self.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }

        Ok(hits)
    }

    fn draw_setup(&self, state: &AppState, hits: &mut Vec<HitBox>) -> Result<()> {
        let card = D2D_RECT_F {
            left: 14.0,
            top: 14.0,
            right: SETUP_LOGICAL_W - 14.0,
            bottom: SETUP_LOGICAL_H - 14.0,
        };
        self.draw_soft_shadow(card, 18.0, 26.0, 4.0, 0.50)?;
        self.fill_rounded_rect(
            card,
            18.0,
            argb(0xFA1E1E1E),
            Some((argb(0x2BFFFFFF), 1.0)),
        )?;

        let c_left = card.left + 26.0; // 40.0
        let c_right = card.right - 26.0; // 420.0
        let mut y = card.top + 22.0; // 36.0

        // Header: title on the right, close button on the left
        let title_fmt = self.text_format(
            20.0,
            DWRITE_FONT_WEIGHT_BOLD,
            true,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            false,
        )?;
        self.draw_text(
            "⏱  تایمر تمرکز",
            &title_fmt,
            D2D_RECT_F {
                left: c_left + 40.0,
                top: y,
                right: c_right,
                bottom: y + 30.0,
            },
            rgba(0xFFFFFF, 1.0),
        )?;

        let close_rect = D2D_RECT_F {
            left: c_left,
            top: y,
            right: c_left + 30.0,
            bottom: y + 26.0,
        };
        let close_bg = if state.hovered == Some(HitTarget::CloseBtn) {
            argb(0x1FFFFFFF)
        } else {
            rgba(0x000000, 0.0)
        };
        self.fill_rounded_rect(close_rect, 8.0, close_bg, None)?;
        let close_fmt = self.text_format(
            14.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            false,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { close_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        self.draw_text("✕", &close_fmt, close_rect, argb(0x9AFFFFFF))?;
        hits.push(HitBox {
            target: HitTarget::CloseBtn,
            rect: close_rect,
        });

        y += 40.0;

        // Subtitle
        let sub_fmt = self.text_format(
            13.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            true,
        )?;
        self.draw_text(
            "زمان‌ها را تنظیم کن و دکمهٔ شروع را بزن. در زمان کار، کامپیوتر آزاد است و فقط یک کارت کوچک روی صفحه می‌ماند؛ در زمان استراحت، صفحه قفل می‌شود.",
            &sub_fmt,
            D2D_RECT_F {
                left: c_left,
                top: y,
                right: c_right,
                bottom: y + 58.0,
            },
            argb(0xA8FFFFFF),
        )?;

        y += 66.0;

        // Presets label
        let lbl_fmt = self.text_format(
            12.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            false,
        )?;
        self.draw_text(
            "پیش‌تنظیم‌ها",
            &lbl_fmt,
            D2D_RECT_F {
                left: c_left,
                top: y,
                right: c_right,
                bottom: y + 18.0,
            },
            argb(0xA8FFFFFF),
        )?;
        y += 24.0;

        // Preset chips (right-to-left)
        let chip_fmt = self.text_format(
            13.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { chip_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        let mut chip_right = c_right;
        for (idx, preset) in PRESETS.iter().enumerate() {
            let (_, m) = self.text_layout(preset.label, &chip_fmt, 200.0, 34.0)?;
            let chip_w = (m.width + 24.0).max(66.0);
            let chip_rect = D2D_RECT_F {
                left: chip_right - chip_w,
                top: y,
                right: chip_right,
                bottom: y + 32.0,
            };
            let bg = if state.hovered == Some(HitTarget::Preset(idx)) {
                argb(0x28FFFFFF)
            } else {
                argb(0x16FFFFFF)
            };
            self.fill_rounded_rect(chip_rect, 9.0, bg, Some((argb(0x26FFFFFF), 1.0)))?;
            self.draw_text(preset.label, &chip_fmt, chip_rect, argb(0xDEFFFFFF))?;
            hits.push(HitBox {
                target: HitTarget::Preset(idx),
                rect: chip_rect,
            });
            chip_right = chip_rect.left - 8.0;
        }

        y += 48.0;

        // 2x2 Grid of numeric inputs (RTL: col 0 on right, col 1 on left)
        let col_gap = 14.0;
        let col_w = (c_right - c_left - col_gap) * 0.5;
        let fields_meta = [
            (0usize, 0usize, "زمان کار (دقیقه)"),
            (0, 1, "استراحت کوتاه (دقیقه)"),
            (1, 0, "استراحت بلند (دقیقه)"),
            (1, 1, "تعداد دوره‌ها"),
        ];

        let box_fmt = self.text_format(
            18.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            false,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { box_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };

        for (idx, &(row, col, label)) in fields_meta.iter().enumerate() {
            let x_left = if col == 0 {
                c_right - col_w
            } else {
                c_left
            };
            let row_y = y + (row as f32) * 76.0;

            self.draw_text(
                label,
                &lbl_fmt,
                D2D_RECT_F {
                    left: x_left,
                    top: row_y,
                    right: x_left + col_w,
                    bottom: row_y + 18.0,
                },
                argb(0xA8FFFFFF),
            )?;

            let box_rect = D2D_RECT_F {
                left: x_left,
                top: row_y + 22.0,
                right: x_left + col_w,
                bottom: row_y + 62.0,
            };
            let focused = state.focused_field == Some(idx);
            let border_color = if focused {
                rgba(0x2783DE, 1.0)
            } else {
                argb(0x30FFFFFF)
            };
            self.fill_rounded_rect(box_rect, 10.0, rgba(0x1C1C1C, 1.0), Some((border_color, 1.2)))?;

            let field = &state.fields[idx];
            let (layout, metrics) =
                self.text_layout(&field.text, &box_fmt, col_w - 16.0, 40.0)?;
            let text_left = box_rect.left + 8.0;
            let text_top = box_rect.top;

            if focused && field.select_all && !field.text.is_empty() {
                let sel_rect = D2D_RECT_F {
                    left: text_left + metrics.left - 3.0,
                    top: text_top + (40.0 - metrics.height) * 0.5 - 1.0,
                    right: text_left + metrics.left + metrics.width + 3.0,
                    bottom: text_top + (40.0 + metrics.height) * 0.5 + 1.0,
                };
                self.fill_rounded_rect(sel_rect, 4.0, argb(0x662783DE), None)?;
            }

            let brush = self.brush(rgba(0xFFFFFF, 1.0))?;
            unsafe {
                self.rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: text_left,
                        y: text_top,
                    },
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }

            if focused && !field.select_all && state.caret_visible {
                let mut cx = 0.0;
                let mut cy = 0.0;
                let mut hm = DWRITE_HIT_TEST_METRICS::default();
                let pos = field.cursor.min(field.text.len()) as u32;
                unsafe {
                    if layout
                        .HitTestTextPosition(pos, false, &mut cx, &mut cy, &mut hm)
                        .is_ok()
                    {
                        let caret_x = text_left + cx;
                        let caret_top = text_top + 10.0;
                        let caret_bot = text_top + 30.0;
                        self.rt.DrawLine(
                            D2D_POINT_2F {
                                x: caret_x,
                                y: caret_top,
                            },
                            D2D_POINT_2F {
                                x: caret_x,
                                y: caret_bot,
                            },
                            &brush,
                            1.5,
                            None,
                        );
                    }
                }
            }

            hits.push(HitBox {
                target: HitTarget::Field(idx),
                rect: box_rect,
            });
        }

        y += 148.0;

        // Error line (if any)
        if let Some(err) = &state.setup_error {
            let err_fmt = self.text_format(
                12.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                true,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?;
            self.draw_text(
                err,
                &err_fmt,
                D2D_RECT_F {
                    left: c_left,
                    top: y,
                    right: c_right,
                    bottom: y + 26.0,
                },
                rgba(0xE8836F, 1.0),
            )?;
            y += 28.0;
        } else {
            y += 14.0;
        }

        // Start button
        let btn_rect = D2D_RECT_F {
            left: c_left,
            top: y,
            right: c_right,
            bottom: y + 44.0,
        };
        let btn_bg = if state.hovered == Some(HitTarget::StartBtn) {
            rgba(0x3E95EA, 1.0)
        } else {
            rgba(0x2783DE, 1.0)
        };
        self.fill_rounded_rect(btn_rect, 11.0, btn_bg, None)?;
        let btn_fmt = self.text_format(
            15.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            true,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { btn_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        self.draw_text("شروع تمرکز", &btn_fmt, btn_rect, rgba(0xFFFFFF, 1.0))?;
        hits.push(HitBox {
            target: HitTarget::StartBtn,
            rect: btn_rect,
        });

        y += 56.0;

        // Footer hint
        let hint_fmt = self.text_format(
            11.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            true,
        )?;
        self.draw_text(
            "در زمان کار، کلید Space یا دکمهٔ ⏸ تایمر را موقتاً متوقف می‌کند. در زمان استراحت، تایپ کردن skip استراحت را رد می‌کند و تایپ کردن unlock برنامه را می‌بندد.",
            &hint_fmt,
            D2D_RECT_F {
                left: c_left,
                top: y,
                right: c_right,
                bottom: card.bottom - 12.0,
            },
            argb(0x7AFFFFFF),
        )?;

        Ok(())
    }

    fn draw_work(&self, state: &AppState, hits: &mut Vec<HitBox>) -> Result<()> {
        let card = D2D_RECT_F {
            left: 12.0,
            top: 12.0,
            right: WIDGET_LOGICAL_W - 12.0,
            bottom: WIDGET_LOGICAL_H - 12.0,
        };
        self.draw_soft_shadow(card, 14.0, 20.0, 3.0, 0.45)?;
        self.fill_rounded_rect(
            card,
            14.0,
            argb(0xF5202020),
            Some((argb(0x2BFFFFFF), 1.0)),
        )?;

        let c_left = card.left + 16.0; // 28.0
        let c_right = card.right - 16.0; // 244.0
        let top_y = card.top + 12.0; // 24.0

        let accent = rgba(0x5E9FE8, 1.0);
        let idle = argb(0x33FFFFFF);

        // Status dot on top right
        let dot_color = if state.paused { idle } else { accent };
        let dot_brush = self.brush(dot_color)?;
        unsafe {
            self.rt.FillEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: c_right - 4.0,
                        y: top_y + 12.0,
                    },
                    radiusX: 4.0,
                    radiusY: 4.0,
                },
                &dot_brush,
            );
        }

        // Left action buttons: Gear and Pause
        let gear_rect = D2D_RECT_F {
            left: c_left,
            top: top_y,
            right: c_left + 26.0,
            bottom: top_y + 24.0,
        };
        let gear_bg = if state.hovered == Some(HitTarget::GearBtn) {
            argb(0x1FFFFFFF)
        } else {
            rgba(0x000000, 0.0)
        };
        self.fill_rounded_rect(gear_rect, 8.0, gear_bg, None)?;
        let icon_fmt = self.text_format(
            14.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            false,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { icon_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        self.draw_text("⚙", &icon_fmt, gear_rect, argb(0x9AFFFFFF))?;
        hits.push(HitBox {
            target: HitTarget::GearBtn,
            rect: gear_rect,
        });

        let pause_rect = D2D_RECT_F {
            left: gear_rect.right + 2.0,
            top: top_y,
            right: gear_rect.right + 28.0,
            bottom: top_y + 24.0,
        };
        let pause_bg = if state.hovered == Some(HitTarget::PauseBtn) {
            argb(0x1FFFFFFF)
        } else {
            rgba(0x000000, 0.0)
        };
        self.fill_rounded_rect(pause_rect, 8.0, pause_bg, None)?;
        let pause_glyph = if state.paused { "▶" } else { "⏸" };
        self.draw_text(pause_glyph, &icon_fmt, pause_rect, argb(0x9AFFFFFF))?;
        hits.push(HitBox {
            target: HitTarget::PauseBtn,
            rect: pause_rect,
        });

        // Phase title on right (RTL)
        let cycle_text = format!(
            "دورهٔ {} از {}",
            to_persian(state.cycle),
            to_persian(state.cycles)
        );
        let phase_text = if state.paused {
            format!("متوقف · {cycle_text}")
        } else {
            format!("زمان کار · {cycle_text}")
        };
        let phase_fmt = self.text_format(
            12.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            true,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            false,
        )?;
        unsafe { phase_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        let (_, phase_m) = self.text_layout(&phase_text, &phase_fmt, 130.0, 24.0)?;
        self.draw_text(
            &phase_text,
            &phase_fmt,
            D2D_RECT_F {
                left: pause_rect.right + 4.0,
                top: top_y,
                right: c_right - 14.0,
                bottom: top_y + 24.0,
            },
            argb(0xF2FFFFFF),
        )?;

        // Cycle dots between pause button and phase text
        let dots_right = (c_right - 14.0 - phase_m.width - 6.0).max(pause_rect.right + 12.0);
        let max_dots_w = (dots_right - (pause_rect.right + 6.0)).max(0.0);
        if max_dots_w >= 10.0 {
            self.draw_cycle_dots(
                state.cycles,
                state.cycle,
                accent,
                top_y + 12.0,
                Some(dots_right),
                None,
                7.5,
                4.5,
                Some(max_dots_w),
            )?;
        }

        // Countdown Clock
        let rem = state.remaining();
        let total_secs = rem.as_secs();
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        let clock_str = format!("{mins:02}:{secs:02}");
        let clock_fmt = self.text_format(
            42.0,
            DWRITE_FONT_WEIGHT_BOLD,
            false,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { clock_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        let clock_color = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: if state.paused { 0.5 } else { 1.0 },
        };
        self.draw_text(
            &clock_str,
            &clock_fmt,
            D2D_RECT_F {
                left: c_left,
                top: top_y + 28.0,
                right: c_right,
                bottom: top_y + 92.0,
            },
            clock_color,
        )?;

        // Progress bar
        let bar_y = top_y + 100.0;
        let track_rect = D2D_RECT_F {
            left: c_left,
            top: bar_y,
            right: c_right,
            bottom: bar_y + 4.0,
        };
        self.fill_rounded_rect(track_rect, 2.0, argb(0x24FFFFFF), None)?;
        let frac = if state.total_secs > 0 {
            let elapsed = state.total_secs as f64 - rem.as_secs_f64();
            (elapsed / state.total_secs as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let fill_w = (c_right - c_left) * frac;
        if fill_w > 0.5 {
            self.fill_rounded_rect(
                D2D_RECT_F {
                    left: c_right - fill_w,
                    top: bar_y,
                    right: c_right,
                    bottom: bar_y + 4.0,
                },
                2.0,
                accent,
                None,
            )?;
        }

        // Hint
        let hint_text = if state.paused {
            "برای ادامه، ▶ را بزن یا کلید Space"
        } else {
            "کارت را بکش تا جابه‌جا شود · ⏸ توقف · ⚙ تنظیمات"
        };
        let hint_fmt = self.text_format(
            10.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            true,
        )?;
        unsafe { hint_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)? };
        self.draw_text(
            hint_text,
            &hint_fmt,
            D2D_RECT_F {
                left: c_left - 4.0,
                top: bar_y + 12.0,
                right: c_right + 4.0,
                bottom: card.bottom - 6.0,
            },
            argb(0x80FFFFFF),
        )?;

        Ok(())
    }

    fn draw_rest(
        &self,
        state: &AppState,
        logical_w: f32,
        logical_h: f32,
        scale: f32,
    ) -> Result<()> {
        // Compute primary monitor center in logical coordinates relative to VirtualScreen top-left
        let vs = virtual_screen();
        let (pw, ph) = primary_screen();
        let pm_left = (-vs.x) as f32 / scale;
        let pm_top = (-vs.y) as f32 / scale;
        let pm_w = pw as f32 / scale;
        let pm_h = ph as f32 / scale;
        let cx = pm_left + pm_w * 0.5;
        let cy = pm_top + pm_h * 0.5;

        // Radial green gradient covering entire virtual screen
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: argb(0xFF163325),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: argb(0xFF0C1712),
            },
        ];
        unsafe {
            let stop_coll = self.rt.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let rad_props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F {
                    x: cx,
                    y: pm_top + pm_h * 0.35,
                },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: (pm_w * 0.85).max(logical_w * 0.65),
                radiusY: (pm_h * 0.90).max(logical_h * 0.65),
            };
            let bg_brush = self
                .rt
                .CreateRadialGradientBrush(&rad_props, None, &stop_coll)?;
            self.rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: logical_w,
                    bottom: logical_h,
                },
                &bg_brush,
            );
        }

        let accent = rgba(0x72BC8F, 1.0);

        // Phase pill
        let pill_text = format!(
            "{} · پس از دورهٔ {} از {}",
            state.phase.label(),
            to_persian(state.cycle),
            to_persian(state.cycles)
        );
        let pill_fmt = self.text_format(
            17.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            true,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { pill_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        let (_, pill_m) = self.text_layout(&pill_text, &pill_fmt, 600.0, 44.0)?;
        let pill_w = pill_m.width + 52.0;
        let pill_h = 38.0;
        let pill_y = cy - 175.0;
        let pill_rect = D2D_RECT_F {
            left: cx - pill_w * 0.5,
            top: pill_y,
            right: cx + pill_w * 0.5,
            bottom: pill_y + pill_h,
        };
        self.fill_rounded_rect(pill_rect, 19.0, argb(0x2472BC8F), None)?;
        let dot_brush = self.brush(accent)?;
        unsafe {
            self.rt.FillEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: pill_rect.right - 19.0,
                        y: pill_y + pill_h * 0.5,
                    },
                    radiusX: 4.5,
                    radiusY: 4.5,
                },
                &dot_brush,
            );
        }
        self.draw_text(
            &pill_text,
            &pill_fmt,
            D2D_RECT_F {
                left: pill_rect.left + 12.0,
                top: pill_rect.top,
                right: pill_rect.right - 26.0,
                bottom: pill_rect.bottom,
            },
            rgba(0x8FD3AC, 1.0),
        )?;

        // Huge Clock
        let rem = state.remaining();
        let total_secs = rem.as_secs();
        let clock_str = format!("{:02}:{:02}", total_secs / 60, total_secs % 60);
        let clock_fmt = self.text_format(
            128.0,
            DWRITE_FONT_WEIGHT_BOLD,
            false,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        unsafe { clock_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        self.draw_text(
            &clock_str,
            &clock_fmt,
            D2D_RECT_F {
                left: cx - 320.0,
                top: cy - 130.0,
                right: cx + 320.0,
                bottom: cy + 32.0,
            },
            rgba(0xFFFFFF, 1.0),
        )?;

        // Progress Bar (460 x 6)
        let bar_w = 460.0;
        let bar_y = cy + 38.0;
        let track_rect = D2D_RECT_F {
            left: cx - bar_w * 0.5,
            top: bar_y,
            right: cx + bar_w * 0.5,
            bottom: bar_y + 6.0,
        };
        self.fill_rounded_rect(track_rect, 3.0, argb(0x26FFFFFF), None)?;
        let frac = if state.total_secs > 0 {
            let elapsed = state.total_secs as f64 - rem.as_secs_f64();
            (elapsed / state.total_secs as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let fill_w = bar_w * frac;
        if fill_w > 0.5 {
            self.fill_rounded_rect(
                D2D_RECT_F {
                    left: track_rect.right - fill_w,
                    top: bar_y,
                    right: track_rect.right,
                    bottom: bar_y + 6.0,
                },
                3.0,
                accent,
                None,
            )?;
        }

        // Cycle dots
        self.draw_cycle_dots(
            state.cycles,
            state.cycle,
            accent,
            bar_y + 32.0,
            None,
            Some(cx),
            12.0,
            6.0,
            Some(460.0),
        )?;

        // Motivational message
        let msg_fmt = self.text_format(
            19.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            true,
        )?;
        self.draw_text(
            "از پشت کامپیوتر بلند شو، آب بخور و به چشم‌هایت استراحت بده.",
            &msg_fmt,
            D2D_RECT_F {
                left: cx - 360.0,
                top: bar_y + 68.0,
                right: cx + 360.0,
                bottom: bar_y + 106.0,
            },
            argb(0xB8FFFFFF),
        )?;

        // Hint
        let hint = if !state.skip_word.is_empty() {
            format!(
                "برای رد کردن استراحت، {} را تایپ کن · برای بستن برنامه، {}",
                state.skip_word, state.unlock_word
            )
        } else {
            format!("برای بستن برنامه، {} را تایپ کن", state.unlock_word)
        };
        let hint_fmt = self.text_format(
            13.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            true,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            true,
        )?;
        self.draw_text(
            &hint,
            &hint_fmt,
            D2D_RECT_F {
                left: cx - 360.0,
                top: bar_y + 114.0,
                right: cx + 360.0,
                bottom: bar_y + 148.0,
            },
            argb(0x6FFFFFFF),
        )?;

        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            if !self.old_bmp.0.is_null() {
                SelectObject(self.mem_dc, self.old_bmp);
            }
            if !self.hbmp.0.is_null() {
                let _ = DeleteObject(self.hbmp);
            }
            if !self.mem_dc.0.is_null() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}
