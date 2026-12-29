use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;

pub(super) struct GraphicsSession(usize);
impl GraphicsSession {
    pub(super) fn start() -> Self {
        let mut token = 0;
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        // SAFETY: initialized input, token is owned until the end of the UI loop.
        unsafe {
            gp::GdiplusStartup(&mut token, &input, null_mut());
        }
        Self(token)
    }
}
impl Drop for GraphicsSession {
    fn drop(&mut self) {
        // SAFETY: all frame-local drawing resources have already been freed.
        if self.0 != 0 {
            unsafe { gp::GdiplusShutdown(self.0) }
        }
    }
}
include!(concat!(env!("OUT_DIR"), "/images.rs"));

struct Palette {
    bg: u32,
    fg: u32,
    muted: u32,
    accent: u32,
    line: u32,
    hover: u32,
    track: u32,
    warning: u32,
}
fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: 0x102b31,
            fg: 0xf5f6ee,
            muted: 0xadc7c5,
            accent: 0x73e6bc,
            line: 0x2c494d,
            hover: 0x1e4145,
            track: 0x38575a,
            warning: 0xffbb79,
        }
    } else {
        Palette {
            bg: 0xf5f6ee,
            fg: 0x102b31,
            muted: 0x496468,
            accent: 0x00684f,
            line: 0xd4dfd8,
            hover: 0xe2ede5,
            track: 0xd1ded8,
            warning: 0x984100,
        }
    }
}
fn bgr(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

pub(super) fn icon(bytes: &'static [u8], w: i32, h: i32) -> HICON {
    // SAFETY: trusted, embedded PNGs; copy to DWORD-aligned memory as required by Win32.
    let mut aligned = vec![0u32; bytes.len().div_ceil(4)];
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), aligned.as_mut_ptr().cast(), bytes.len());
        CreateIconFromResourceEx(
            aligned.as_ptr().cast(),
            bytes.len() as u32,
            1,
            0x30000,
            w,
            h,
            0,
        )
    }
}

struct Canvas {
    dc: HDC,
    width: i32,
    dark: bool,
    p: Palette,
}
impl Canvas {
    fn px(&self, n: i32) -> i32 {
        (n * self.width + WIDTH / 2).div_euclid(WIDTH)
    }
    fn bounds(&self, r: RECT) -> RECT {
        RECT {
            left: self.px(r.left),
            top: self.px(r.top),
            right: self.px(r.right),
            bottom: self.px(r.bottom),
        }
    }
    fn block(&self, r: RECT, color: u32, radius: i32) {
        let r = self.bounds(r);
        if r.right <= r.left {
            return;
        }
        // SAFETY: stock objects stay selected only in this frame's private memory DC.
        unsafe {
            SetDCBrushColor(self.dc, bgr(color));
            if radius == 0 || !self.rounded(r, color, self.px(radius * 2)) {
                FillRect(self.dc, &r, GetStockObject(DC_BRUSH));
            }
        }
    }
    fn rounded(&self, r: RECT, color: u32, diameter: i32) -> bool {
        let d = diameter.min(r.right - r.left).min(r.bottom - r.top);
        if d < 2 {
            return false;
        }
        // SAFETY: GDI+ borrows the DC only for this shape. Match its clip to the scroll area.
        unsafe {
            let mut clip = RECT::default();
            GetClipBox(self.dc, &mut clip);
            let (mut g, mut path, mut brush) = (null_mut(), null_mut(), null_mut());
            if gp::GdipCreateFromHDC(self.dc, &mut g) != gp::Ok {
                return false;
            }
            let mut painted = false;
            if gp::GdipCreatePath(gp::FillModeWinding, &mut path) == gp::Ok {
                if gp::GdipCreateSolidFill(0xff000000 | color, &mut brush) == gp::Ok {
                    gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
                    gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
                    gp::GdipSetClipRectI(
                        g,
                        clip.left,
                        clip.top,
                        clip.right - clip.left,
                        clip.bottom - clip.top,
                        gp::CombineModeReplace,
                    );
                    for (x, y, angle) in [
                        (r.left, r.top, 180.),
                        (r.right - d, r.top, 270.),
                        (r.right - d, r.bottom - d, 0.),
                        (r.left, r.bottom - d, 90.),
                    ] {
                        gp::GdipAddPathArcI(path, x, y, d, d, angle, 90.);
                    }
                    painted = gp::GdipFillPath(g, brush.cast(), path) == gp::Ok;
                    gp::GdipDeleteBrush(brush.cast());
                }
                gp::GdipDeletePath(path);
            }
            gp::GdipDeleteGraphics(g);
            painted
        }
    }
    fn text(&self, r: RECT, s: &str, size: i32, color: u32) {
        self.label(r, s, size, color, DT_LEFT)
    }
    fn right(&self, r: RECT, s: &str, size: i32, color: u32) {
        self.label(r, s, size, color, DT_RIGHT)
    }
    fn label(&self, r: RECT, s: &str, size: i32, color: u32, align: u32) {
        let mut r = self.bounds(r);
        // SAFETY: select the previous font back before releasing the temporary font.
        unsafe {
            let font = CreateFontW(
                -self.px(size),
                0,
                0,
                0,
                if size >= 16 { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Segoe UI").as_ptr(),
            );
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, bgr(color));
            DrawTextW(
                self.dc,
                wide(s).as_ptr(),
                -1,
                &mut r,
                align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
            DeleteObject(font);
        }
    }
    fn image(&self, index: usize, x: i32, y: i32) {
        let (w, h) = match index {
            0..=3 => (24, 24),
            20 => (96, 33),
            21 => (48, 48),
            _ => (16, 16),
        };
        let variant = match self.width * 100 / WIDTH {
            ..=112 => 0,
            113..=137 => 1,
            138..=174 => 2,
            _ => 3,
        };
        let bytes = IMAGES[(usize::from(self.dark) * 22 + index) * 4 + variant];
        let (w, h) = (self.px(w), self.px(h));
        let handle = icon(bytes, w, h);
        // SAFETY: each icon has exactly one owner and is freed after the synchronous draw.
        unsafe {
            if !handle.is_null() {
                DrawIconEx(
                    self.dc,
                    self.px(x),
                    self.px(y),
                    handle,
                    w,
                    h,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                DestroyIcon(handle);
            }
        }
    }
    fn button(&self, v: &mut View, r: RECT, id: u32) {
        let idx = v.hits.len();
        v.hits.push((r, id));
        if v.hover == Some(idx) || v.focus == Some(idx) {
            self.block(r, self.p.hover, 8);
            if v.focus == Some(idx) {
                // SAFETY: synchronous frame around the keyboard target.
                unsafe {
                    SetDCBrushColor(self.dc, bgr(self.p.accent));
                    FrameRect(self.dc, &self.bounds(r), GetStockObject(DC_BRUSH));
                }
            }
        }
    }
    fn clip(&self, top: i32, bottom: i32) {
        // SAFETY: clipping applies only to this private bitmap.
        unsafe {
            IntersectClipRect(self.dc, 0, self.px(top), self.width, self.px(bottom));
        }
    }
    fn unclip(&self) {
        // SAFETY: the offscreen DC starts with no clipping region.
        unsafe {
            SelectClipRgn(self.dc, null_mut());
        }
    }
}
pub(super) fn cards(s: &State, v: &View) -> Vec<(usize, Account)> {
    let mut rows = Vec::new();
    for p in 0..PROVIDERS.len() {
        let mut accounts = s.visible(p);
        accounts.retain(|a| a.status != codex::RECONNECT);
        if p == 0 && !s.data.expanded && accounts.len() > 1 {
            let selected = if s.demo {
                v.demo_id.max(1)
            } else {
                s.data.selected
            };
            let i = accounts.iter().position(|a| a.id == selected).unwrap_or(0);
            rows.push((p, accounts.swap_remove(i)));
        } else {
            rows.extend(accounts.into_iter().map(|a| (p, a)))
        }
    }
    rows
}
fn group_height(a: &Account) -> i32 {
    62 + 28 * a.metrics.len().max(1) as i32
}
fn natural_height(s: &State, v: &View) -> i32 {
    if v.settings {
        return HEIGHT;
    }
    let body = cards(s, v)
        .iter()
        .map(|(_, a)| group_height(a))
        .sum::<i32>();
    HEAD + body.max(154) + FOOT
}
pub(super) fn height(s: &State, v: &View) -> i32 {
    natural_height(s, v).min(if v.limit == 0 { HEIGHT } else { v.limit })
}

fn settings(c: &Canvas, s: &State, v: &mut View, bottom: i32) {
    let p = &c.p;
    c.button(v, rect(12, 12, 40, 40), 12);
    c.image(6, 24, 24);
    c.text(rect(60, 10, 230, 42), "Ajustes", 22, p.fg);
    c.image(20, 318, 15);
    c.block(rect(0, 63, WIDTH, 1), p.line, 0);
    c.clip(64, bottom);
    let y = 64 - s.scroll;
    c.text(
        rect(20, y + 8, 350, 32),
        "Cuentas y proveedores",
        16,
        p.muted,
    );
    let count = s.data.accounts.len();
    let ai = match count {
        _ if s.data.accounts.iter().any(|a| a.status == codex::RECONNECT) => {
            "Reconectá tu cuenta".into()
        }
        0 => "Usar cuenta de ChatGPT".into(),
        1 => "1 cuenta conectada".into(),
        _ => format!("{count} cuentas conectadas"),
    };
    let google = s.data.google.is_some();
    let kimi = s.data.kimi.is_some();
    for (row, (index, detail, button, id)) in [
        (
            0,
            ai.as_str(),
            if count > 0 { "Administrar" } else { "Conectar" },
            if count > 0 { 100 } else { 4 },
        ),
        (
            3,
            match &s.data.google {
                Some(a) if !a.status.is_empty() => a.status,
                Some(_) => "Google · Conectado",
                None => "Google · Antigravity CLI",
            },
            if google { "Administrar" } else { "Conectar" },
            if google { 13 } else { 14 },
        ),
        (
            2,
            match &s.data.kimi {
                Some(a) if !a.status.is_empty() => a.status,
                Some(_) => "Kimi Code · Conectado",
                None => "Clave de Kimi Code · kimi.ai",
            },
            if kimi { "Administrar" } else { "Configurar" },
            15,
        ),
        (1, "Free · Consulta manual", "Abrir Claude", 101),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 42 + row as i32 * 66;
        c.button(v, rect(10, top, 414, 62), id);
        c.image(index, 22, top + 19);
        c.text(rect(60, top + 6, 204, 26), PROVIDERS[index].0, 17, p.fg);
        let account = match index {
            0 => s.data.accounts.iter().find(|a| a.id == s.data.selected),
            3 => s.data.google.as_ref(),
            2 => s.data.kimi.as_ref(),
            _ => None,
        };
        let identity = account
            .filter(|a| a.status.is_empty() && (index != 0 || count == 1))
            .map(|a| a.label(s.data.private, 1));
        c.text(
            rect(60, top + 31, 224, 24),
            identity.as_deref().unwrap_or(detail),
            13,
            p.muted,
        );
        c.right(rect(286, top + 14, 101, 34), button, 14, p.accent);
        c.image(
            match id {
                101 => 8,
                4 | 14 => 11,
                _ => 7,
            },
            398,
            top + 23,
        );
    }
    c.block(rect(20, y + 314, 394, 1), p.line, 0);
    c.text(rect(20, y + 325, 350, 32), "Preferencias", 16, p.muted);
    for (i, (label, on, id, image)) in [
        ("Apariencia", false, 19, 15),
        ("Ocultar correos", s.data.private, 2, 13),
        ("Mostrar todas las cuentas", s.data.expanded, 3, 14),
        ("Modo de demostración", s.demo, 7, 16),
        ("Iniciar con Windows", v.startup, 26, 9),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 356 + i as i32 * 42;
        c.button(v, rect(10, top + 3, 414, 42), id);
        c.image(image, 24, top + 16);
        c.text(rect(56, top, 220, 48), label, 15, p.fg);
        if id == 19 {
            let name = match s.data.theme {
                Theme::System => "Seguir Windows",
                Theme::Light => "Claro",
                Theme::Dark => "Oscuro",
            };
            c.right(rect(275, top, 112, 48), name, 14, p.accent);
            c.image(7, 398, top + 16);
        } else {
            c.block(
                rect(374, top + 13, 38, 22),
                if on { p.accent } else { p.muted },
                11,
            );
            c.block(rect(if on { 393 } else { 377 }, top + 16, 16, 16), p.bg, 8);
        }
    }
    c.unclip();
}
fn account_name(s: &State, a: &Account, index: usize) -> String {
    let n = if s.demo {
        a.id as usize
    } else if index == 0 {
        s.data
            .accounts
            .iter()
            .position(|b| b.id == a.id)
            .unwrap_or(0)
            + 1
    } else {
        1
    };
    a.label(s.data.private, n)
}
fn panel(c: &Canvas, s: &State, v: &mut View, bottom: i32) {
    let p = &c.p;
    c.image(20, 20, 13);
    if s.demo {
        c.text(rect(135, 12, 132, 36), "Demostración", 14, p.accent)
    }
    let entries = cards(s, v);
    if !s.demo && !entries.is_empty() {
        c.button(v, rect(332, 10, 40, 40), 1);
        c.image(if s.busy.is_some() { 19 } else { 4 }, 344, 22);
    }
    c.button(v, rect(378, 10, 40, 40), 9);
    c.image(5, 390, 22);
    let offline = s.offline && !s.demo;
    if offline {
        c.image(12, 22, 59);
        c.text(rect(48, 52, 360, 30), network::OFFLINE, 15, p.warning);
    }
    if entries.is_empty() {
        if !offline {
            c.image(21, 193, 73);
        }
        c.label(
            rect(12, 129, 410, 28),
            if s.data.accounts.is_empty() && s.data.google.is_none() && s.data.kimi.is_none() {
                "Conectá tu primera cuenta"
            } else {
                "Reconectá tu cuenta desde Ajustes"
            },
            18,
            p.fg,
            DT_CENTER,
        );
        c.button(v, rect(123, 167, 188, 40), 9);
        c.label(
            rect(123, 167, 188, 40),
            "Elegir proveedor",
            16,
            p.accent,
            DT_CENTER,
        );
        return;
    }
    if !offline {
        c.text(rect(22, 53, 125, 30), "Límite", 13, p.muted);
        c.right(rect(202, 53, 106, 30), "Restante", 13, p.muted);
        c.right(rect(315, 53, 97, 30), "Reinicia en", 13, p.muted);
    }
    c.block(rect(20, 87, 394, 1), p.line, 0);
    c.clip(HEAD, bottom);
    let mut y = HEAD - s.scroll;
    for (index, a) in entries {
        let h = group_height(&a);
        c.button(v, rect(10, y + 6, 414, 39), 100 + index as u32);
        c.image(index, 21, y + 13);
        c.text(rect(55, y + 6, 114, 38), PROVIDERS[index].0, 17, p.fg);
        if index == 0 {
            let plan = match a.plan.as_str() {
                "plus" => "Plus",
                "pro" => "Pro",
                "free" => "Free",
                other => other,
            };
            c.text(rect(126, y + 6, 62, 38), plan, 13, p.muted);
        }
        if a.status.is_empty() {
            c.right(
                rect(187, y + 6, 200, 38),
                &account_name(s, &a, index),
                14,
                p.muted,
            );
        } else {
            c.right(rect(184, y + 6, 204, 38), "Sin actualizar", 14, p.warning);
        }
        c.image(if index == 0 { 7 } else { 8 }, 397, y + 17);
        if a.metrics.is_empty() {
            c.text(rect(22, y + 46, 375, 28), "Sin datos de cuota", 14, p.muted)
        }
        for (i, (name, n, t)) in a.metrics.iter().enumerate() {
            let top = y + 46 + 28 * i as i32;
            let stale = offline || t.is_some_and(|time| time <= now()) || !a.status.is_empty();
            let color = if stale {
                p.muted
            } else if *n <= 15 {
                p.warning
            } else {
                p.accent
            };
            c.text(rect(22, top, 119, 28), name, 14, p.fg);
            c.block(rect(146, top + 11, 98, 6), p.track, 3);
            let filled = (*n).min(100) as i32 * 98;
            if filled > 0 {
                c.block(
                    rect(146, top + 11, ((filled + 50) / 100).max(1), 6),
                    color,
                    3,
                )
            }
            c.right(
                rect(248, top, 60, 28),
                &format!("{n} %"),
                16,
                if stale || *n <= 15 { color } else { p.fg },
            );
            c.right(rect(314, top, 98, 28), &remaining(*t), 14, p.muted);
        }
        y += h;
        if y < bottom {
            c.block(rect(20, y - 1, 394, 1), p.line, 0);
        }
    }
    c.unclip();
}
fn footer(c: &Canvas, s: &State, v: &mut View, top: i32) {
    let p = &c.p;
    c.block(rect(0, top, WIDTH, 1), p.line, 0);
    if s.offline && !s.demo && !v.settings {
        let last = cards(s, v)
            .iter()
            .filter(|(_, a)| !a.metrics.is_empty())
            .map(|(_, a)| a.updated)
            .min()
            .unwrap_or(0);
        let text = if last == 0 {
            "Se actualizará cuando vuelva internet".into()
        } else if now().saturating_sub(last) < 60 {
            "Datos guardados hace menos de un minuto".into()
        } else {
            format!(
                "Últimos datos guardados · hace {} min",
                now().saturating_sub(last) / 60
            )
        };
        c.text(rect(20, top, 394, FOOT), &text, 14, p.muted);
        return;
    }
    if let Some(n) = &v.notice {
        c.image(if n.success { 18 } else { 12 }, 20, top + 15);
        c.text(
            rect(48, top + 2, 370, 20),
            n.provider,
            14,
            if n.success { p.accent } else { p.warning },
        );
        c.text(rect(48, top + 21, 372, 21), n.detail, 13, p.fg);
        return;
    }
    if s.demo && !v.settings {
        c.text(rect(20, top, 200, FOOT), "Datos ficticios", 14, p.muted);
        c.button(v, rect(270, top + 4, 152, 38), 7);
        c.right(rect(270, top, 141, FOOT), "Salir de la demo", 14, p.accent);
        return;
    }
    if !s.message.is_empty() {
        c.image(if s.busy.is_some() { 19 } else { 12 }, 20, top + 15);
        c.text(rect(47, top, 375, FOOT), s.message, 14, p.fg);
        return;
    }
    let entries = cards(s, v);
    let stale = entries.iter().find(|(_, a)| !a.status.is_empty());
    if let Some((_, a)) = stale {
        c.image(12, 20, top + 15);
        c.text(rect(47, top, 370, FOOT), a.status, 14, p.warning);
    } else if s
        .data
        .accounts
        .iter()
        .chain(s.data.google.iter())
        .chain(s.data.kimi.iter())
        .any(|a| a.status == codex::RECONNECT)
        && !s.demo
    {
        c.image(12, 20, top + 15);
        c.text(
            rect(47, top, 370, FOOT),
            "Hay una cuenta por reconectar en Ajustes",
            14,
            p.warning,
        );
    } else {
        c.image(9, 21, top + 15);
        let last = entries.iter().map(|(_, a)| a.updated).min().unwrap_or(0);
        let age = now().saturating_sub(last) / 60;
        let status = if last == 0 || v.settings {
            if s.offline {
                network::OFFLINE.into()
            } else {
                "Actualización cada 5 min".into()
            }
        } else if age == 0 {
            "Actualizado recién".into()
        } else {
            format!("Actualizado hace {age} min")
        };
        c.text(rect(47, top, 250, FOOT), &status, 13, p.muted);
        if !v.settings && last > 0 {
            c.right(rect(294, top, 118, FOOT), "Cada 5 min", 13, p.muted)
        }
    }
}
pub(super) fn draw(target: HDC, r: RECT, s: &mut State, v: &mut View) {
    if r.right <= 0 || r.bottom <= 0 {
        return;
    }
    let bottom = height(s, v) - FOOT;
    v.max_scroll = natural_height(s, v) - bottom - FOOT;
    s.scroll = s.scroll.clamp(0, v.max_scroll);
    v.hits.clear();
    // SAFETY: draw into a compatible bitmap, restore the borrowed bitmap before teardown.
    unsafe {
        let dc = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, r.right, r.bottom);
        let old = SelectObject(dc, bitmap);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        let c = Canvas {
            dc,
            width: r.right,
            dark: v.dark,
            p: palette(v.dark),
        };
        c.block(rect(0, 0, WIDTH, HEIGHT + 2), c.p.bg, 0);
        if v.settings {
            settings(&c, s, v, bottom)
        } else {
            panel(&c, s, v, bottom)
        }
        if v.max_scroll > 0 {
            let top = if v.settings { 64 } else { HEAD };
            let area = bottom - top;
            let thumb = area * area / (area + v.max_scroll);
            c.block(
                rect(
                    WIDTH - 6,
                    top + s.scroll * (area - thumb) / v.max_scroll,
                    3,
                    thumb,
                ),
                c.p.muted,
                1,
            );
        }
        footer(&c, s, v, bottom);
        BitBlt(target, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}
