use super::*;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
mod paint;
use paint::{cards, draw, height};

const TRAY: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02a3;
const WIDTH: i32 = 434;
const HEIGHT: i32 = 680;
const HEAD: i32 = 88;
const FOOT: i32 = 46;
thread_local! {
    static APP:RefCell<State>=RefCell::new(State::load());
    static VIEW:RefCell<View>=RefCell::new(View::default());
}

#[derive(Default)]
struct View {
    startup: bool,
    alias: Option<String>,
    settings: bool,
    menu: bool,
    explorer: u32,
    demo_id: u64,
    notice: Option<Notice>,
    hits: Vec<(RECT, u32)>,
    hover: Option<usize>,
    focus: Option<usize>,
    max_scroll: i32,
    limit: i32,
    dark: bool,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn remaining(reset: Option<u64>) -> String {
    let Some(t) = reset else { return "—".into() };
    let m = t.saturating_sub(now()).div_ceil(60);
    match m {
        0 => "Vencido".into(),
        1..60 => format!("{m} min"),
        _ if m.is_multiple_of(1440) => format!("{} d", m / 1440),
        60..1440 if m.is_multiple_of(60) => format!("{} h", m / 60),
        60..1440 => format!("{} h {:02} m", m / 60, m % 60),
        _ => format!("{} d {} h", m / 1440, m % 24),
    }
}
fn panel_height() -> i32 {
    APP.with_borrow(|s| VIEW.with_borrow(|v| height(s, v)))
}

fn windows_dark(value: &str) -> bool {
    let mut light = 1u32;
    // SAFETY: RegGetValueW writes a single DWORD to a four-byte buffer.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut 4,
        ) == 0
            && light == 0
    }
}
fn theme(w: HWND) {
    let dark = match APP.with_borrow(|s| s.data.theme) {
        Theme::Light => false,
        Theme::Dark => true,
        Theme::System => windows_dark("AppsUseLightTheme"),
    };
    VIEW.with_borrow_mut(|v| v.dark = dark);
    // SAFETY: both DWM attributes use 32-bit values copied synchronously.
    unsafe {
        for (attr, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND),
            (DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32),
        ] {
            DwmSetWindowAttribute(w, attr as u32, (&value as *const i32).cast(), 4);
        }
        InvalidateRect(w, null(), 0);
    }
}

unsafe extern "system" fn alias_dialog(w: HWND, msg: u32, wp: WPARAM, _: LPARAM) -> isize {
    // SAFETY: all control IDs belong to the modal dialog in build.rs; UTF-16 buffers
    // are borrowed only until the corresponding synchronous Win32 call returns.
    unsafe {
        match msg {
            WM_INITDIALOG => {
                let text = VIEW.with_borrow(|v| wide(v.alias.as_deref().unwrap_or_default()));
                SetDlgItemTextW(w, 303, text.as_ptr());
                SendDlgItemMessageW(w, 303, 0x00c5, 32, 0); // EM_SETLIMITTEXT
                1
            }
            WM_COMMAND if wp & 0xffff == IDOK as usize => {
                let mut buf = [0u16; 33];
                let n = GetDlgItemTextW(w, 303, buf.as_mut_ptr(), buf.len() as i32);
                let value = String::from_utf16_lossy(&buf[..n as usize])
                    .trim()
                    .to_owned();
                if value.contains('@')
                    || value.starts_with("sk-")
                    || value.contains(char::is_control)
                {
                    SetDlgItemTextW(
                        w,
                        304,
                        wide("Usá un nombre corto, sin correos ni claves.").as_ptr(),
                    );
                    return 1;
                }
                VIEW.with_borrow_mut(|v| v.alias = Some(value));
                EndDialog(w, IDOK as isize);
                1
            }
            WM_CLOSE | WM_COMMAND if msg == WM_CLOSE || wp & 0xffff == IDCANCEL as usize => {
                EndDialog(w, IDCANCEL as isize);
                1
            }
            _ => 0,
        }
    }
}

fn edit_alias(w: HWND, command: u32) {
    let Some((id, identity, alias)) = APP.with_borrow_mut(|s| {
        let id = match command {
            24 => google::ID,
            25 => kimi::ID,
            _ => s.data.selected,
        };
        s.data
            .account_mut(id)
            .map(|a| (id, a.email.clone(), a.alias.clone()))
    }) else {
        return;
    };
    VIEW.with_borrow_mut(|v| {
        v.menu = true;
        v.alias = Some(alias)
    });
    // SAFETY: the resource is embedded in this module. No state borrow across the dialog loop.
    let result = unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            301usize as _,
            w,
            Some(alias_dialog),
            0,
        )
    };
    let value = VIEW.with_borrow_mut(|v| {
        v.menu = false;
        v.alias.take()
    });
    if result == IDOK as isize
        && let Some(value) = value
    {
        APP.with_borrow_mut(|s| {
            if let Some(a) = s.data.account_mut(id)
                && a.email == identity
            {
                a.alias = value;
                s.save()
            }
        });
    }
    // SAFETY: the owner remains valid after closing its modal dialog.
    unsafe {
        InvalidateRect(w, null(), 0);
    }
}
fn menu(w: HWND, kind: u32) {
    let mut items = Vec::<(u32, String, bool)>::new();
    APP.with_borrow(|s| match kind {
        100 => {
            let demo = s.demo && !VIEW.with_borrow(|v| v.settings);
            let accounts = if demo {
                s.visible(0)
            } else {
                s.data.accounts.clone()
            };
            for (i, a) in accounts.iter().enumerate() {
                let name = a.label(s.data.private, i + 1);
                let selected = if demo {
                    VIEW.with_borrow(|v| v.demo_id.max(1))
                } else {
                    s.data.selected
                };
                let pct = if a.status.is_empty() {
                    a.metrics
                        .first()
                        .map_or(String::new(), |(_, n, _)| format!("   {n} %"))
                } else {
                    format!("   {}", a.status)
                };
                items.push((200 + i as u32, format!("{name}{pct}"), a.id == selected));
            }
            if !demo {
                items.push((4, "Agregar cuenta de OpenAI".into(), false));
                if s.data.selected != 0 {
                    items.push((23, "Editar alias de la cuenta seleccionada…".into(), false));
                    items.push((5, "Reconectar cuenta seleccionada".into(), false));
                    items.push((6, "Desconectar cuenta seleccionada".into(), false));
                }
                items.push((10, "Abrir consumo en ChatGPT".into(), false));
            }
        }
        13 => items.extend([
            (24, "Editar alias…".into(), false),
            (14, "Iniciar sesión en Google".into(), false),
            (16, "Desvincular del widget".into(), false),
        ]),
        15 => {
            if s.data.kimi.is_some() {
                items.push((25, "Editar alias…".into(), false))
            }
            items.push((102, "Obtener clave en kimi.ai".into(), false));
            items.push((17, "Ingresar clave de Kimi Code".into(), false));
            if s.data.kimi.is_some() {
                items.push((18, "Desconectar y borrar clave".into(), false))
            }
        }
        19 => items.extend([
            (20, "Seguir Windows".into(), s.data.theme == Theme::System),
            (21, "Claro".into(), s.data.theme == Theme::Light),
            (22, "Oscuro".into(), s.data.theme == Theme::Dark),
        ]),
        _ => items.extend([
            (1, "Actualizar".into(), false),
            (9, "Ajustes".into(), false),
            (8, "Salir de Vigía".into(), false),
        ]),
    });
    // SAFETY: no RefCell borrow spans TrackPopupMenu's nested message loop.
    unsafe {
        let m = CreatePopupMenu();
        for (id, label, checked) in items {
            AppendMenuW(
                m,
                if checked { MF_CHECKED } else { MF_STRING },
                id as usize,
                wide(&label.replace('&', "&&")).as_ptr(),
            );
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        VIEW.with_borrow_mut(|v| {
            v.menu = true;
            if let Some((r, _)) = v.focus.and_then(|i| v.hits.get(i)) {
                let mut bounds = RECT::default();
                GetClientRect(w, &mut bounds);
                pt.x = r.left * bounds.right / WIDTH;
                pt.y = r.bottom * bounds.right / WIDTH;
                ClientToScreen(w, &mut pt);
            }
        });
        SetForegroundWindow(w);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, w, null());
        DestroyMenu(m);
        VIEW.with_borrow_mut(|v| v.menu = false);
        if id != 0 {
            act(w, id as u32)
        }
    }
}

fn startup(set: Option<bool>) -> Result<bool, ()> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide("Vigia");
    let path = std::env::current_exe().map_err(|_| ())?;
    let command = wide(&format!("\"{}\" --tray", path.display()));
    let mut size = std::mem::size_of_val(command.as_slice()) as u32;
    // SAFETY: all strings are terminated and live throughout each call; sizes are bytes.
    unsafe {
        if set == Some(true) {
            return (RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                size,
            ) == 0)
                .then_some(true)
                .ok_or(());
        }
        let mut buf = vec![0u16; command.len()];
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        );
        if result == ERROR_FILE_NOT_FOUND || result == ERROR_MORE_DATA {
            return Ok(false);
        }
        if result != 0 {
            return Err(());
        }
        let enabled = String::from_utf16_lossy(&buf)
            .eq_ignore_ascii_case(&String::from_utf16_lossy(&command));
        if enabled && set == Some(false) {
            return (RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) == 0)
                .then_some(false)
                .ok_or(());
        }
        Ok(enabled)
    }
}
fn act(w: HWND, id: u32) {
    // SAFETY: only fixed, trusted provider URLs reach ShellExecuteW.
    unsafe {
        match id {
            23..=25 => {
                edit_alias(w, id);
                return;
            }
            8 => {
                DestroyWindow(w);
                return;
            }
            13 | 15 | 100 | 11 | 19 => {
                menu(w, id);
                return;
            }
            10 | 101..=103 => {
                let p = if id == 10 { 0 } else { id - 100 };
                ShellExecuteW(
                    w,
                    wide("open").as_ptr(),
                    wide(PROVIDERS[p as usize].1).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
                return;
            }
            _ => {}
        }
        APP.with_borrow_mut(|s| {
            if matches!(id, 1 | 4 | 5 | 14 | 17) {
                s.connectivity(network::offline());
            }
            let selected = s.data.selected;
            if matches!(id,4..=6|14|16..=18) {
                if s.busy.is_some() {
                    s.message = "Esperá a que termine la consulta…";
                    return;
                }
                s.demo = false;
                VIEW.with_borrow_mut(|v| v.notice = None);
                KillTimer(w, 4);
            }
            match id {
                1 => s.start(Action::Read, 0),
                2 => s.data.private = !s.data.private,
                3 => s.data.expanded = !s.data.expanded,
                4 => s.start(
                    Action::Login,
                    now().max(s.data.accounts.iter().map(|a| a.id).max().unwrap_or(0) + 1),
                ),
                5 => s.start(Action::Login, selected),
                6 => s.start(Action::Logout, selected),
                7 => {
                    s.demo = !s.demo;
                    VIEW.with_borrow_mut(|v| v.settings = false)
                }
                9 | 12 => VIEW.with_borrow_mut(|v| {
                    v.settings = id == 9;
                    if v.settings {
                        v.startup = startup(None).unwrap_or(false)
                    }
                }),
                26 => VIEW.with_borrow_mut(|v| match startup(Some(!v.startup)) {
                    Ok(on) => v.startup = on,
                    Err(()) => s.message = "No se pudo cambiar el inicio con Windows",
                }),
                14 => s.start(Action::Login, google::ID),
                16 => s.start(Action::Logout, google::ID),
                17 => s.start(Action::Login, kimi::ID),
                18 => s.start(Action::Logout, kimi::ID),
                20 => s.data.theme = Theme::System,
                21 => s.data.theme = Theme::Light,
                22 => s.data.theme = Theme::Dark,
                200.. => {
                    let demo = s.demo && !VIEW.with_borrow(|v| v.settings);
                    let accounts = if demo {
                        s.visible(0)
                    } else {
                        s.data.accounts.clone()
                    };
                    if let Some(a) = accounts.get((id - 200) as usize) {
                        if demo {
                            VIEW.with_borrow_mut(|v| v.demo_id = a.id)
                        } else {
                            s.data.selected = a.id
                        }
                    }
                }
                _ => {}
            }
            if s.refresh_pending {
                s.start(Action::Read, 0)
            }
            if matches!(id, 3 | 7 | 9 | 12 | 200..) {
                s.scroll = 0;
                VIEW.with_borrow_mut(|v| {
                    v.focus = None;
                    v.hover = None;
                    v.hits.clear()
                })
            }
            if matches!(id,2|3|20..=22|200..) {
                s.save()
            }
        });
        if APP.with_borrow(|s| s.busy.is_some()) {
            SetTimer(w, 3, 400, None);
        }
        if matches!(id, 20..=22) {
            theme(w)
        }
        if id >= 200 {
            tray(w, NIM_MODIFY)
        }
        if id == 9 && IsWindowVisible(w) == 0 {
            position(w, true)
        } else if matches!(id, 3 | 7 | 9 | 12 | 200..) {
            position(w, false)
        }
        InvalidateRect(w, null(), 0);
    }
}

fn notification(w: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: w,
        uID: 1,
        ..Default::default()
    }
}
fn notify(w: HWND, n: Notice) {
    let mut data = notification(w);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = if n.success { NIIF_INFO } else { NIIF_WARNING };
    for (dest, ch) in data
        .szInfoTitle
        .iter_mut()
        .take(63)
        .zip(format!("Vigía · {}", n.provider).encode_utf16())
    {
        *dest = ch
    }
    for (dest, ch) in data
        .szInfo
        .iter_mut()
        .take(255)
        .zip(n.detail.encode_utf16())
    {
        *dest = ch
    }
    VIEW.with_borrow_mut(|v| v.notice = Some(n));
    // SAFETY: the strings are bounded and zero terminated.
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &data);
        if IsWindowVisible(w) != 0 {
            SetTimer(w, 4, 20000, None);
        }
    }
}
fn tray(w: HWND, op: u32) {
    let mut data = notification(w);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY;
    let tip = APP.with_borrow(|s| {
        let mut lines = vec!["Vigía".to_string()];
        if s.offline && !s.demo {
            return format!("Vigía\n{}", network::OFFLINE);
        }
        if !s.demo {
            for (p, a) in VIEW.with_borrow(|v| cards(s, v)) {
                if a.status.is_empty()
                    && let Some((label, n, _)) = a
                        .metrics
                        .iter()
                        .filter(|(_, _, t)| t.is_none_or(|t| t > now()))
                        .min_by_key(|(_, n, _)| *n)
                {
                    lines.push(format!("{} · {label}: {n} %", PROVIDERS[p].0));
                }
            }
        }
        lines.join("\n")
    });
    for (slot, ch) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
        *slot = ch
    }
    // SAFETY: the shell copies icon data. Destroy only the owned PNG icon.
    unsafe {
        let dark = windows_dark("SystemUsesLightTheme");
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(w));
        let bytes: &[u8] = match (dark, size) {
            (true, 0..=16) => include_bytes!("../brand/vigia/icons/blanco-16.png"),
            (false, 0..=16) => include_bytes!("../brand/vigia/icons/negro-16.png"),
            (true, 17..=20) => include_bytes!("../brand/vigia/icons/blanco-20.png"),
            (false, 17..=20) => include_bytes!("../brand/vigia/icons/negro-20.png"),
            (true, 21..=24) => include_bytes!("../brand/vigia/icons/blanco-24.png"),
            (false, 21..=24) => include_bytes!("../brand/vigia/icons/negro-24.png"),
            (true, _) => include_bytes!("../brand/vigia/icons/blanco-32.png"),
            _ => include_bytes!("../brand/vigia/icons/negro-32.png"),
        };
        let icon = paint::icon(bytes, size, size);
        data.hIcon = if icon.is_null() {
            LoadIconW(GetModuleHandleW(null()), 1 as _)
        } else {
            icon
        };
        Shell_NotifyIconW(op, &data);
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
}

fn position(w: HWND, open: bool) {
    // SAFETY: use the taskbar icon rect when available, screen coordinates throughout.
    unsafe {
        if !open && IsWindowVisible(w) == 0 {
            return;
        }
        let mut anchor = RECT::default();
        let key = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: w,
            uID: 1,
            ..Default::default()
        };
        if Shell_NotifyIconGetRect(&key, &mut anchor) != 0 {
            GetWindowRect(w, &mut anchor);
        }
        let mon = MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(mon, &mut info);
        let r = info.rcWork;
        let mut dpi = GetDpiForWindow(w);
        let mut dy = dpi;
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
        let scale = (dpi as i32)
            .min((r.right - r.left - 16) * 96 / WIDTH)
            .max(1);
        VIEW.with_borrow_mut(|v| {
            v.limit = ((r.bottom - r.top - 16) * 96 / scale).clamp(210, HEIGHT);
            if open {
                v.focus = None;
                v.hover = None
            }
        });
        let (width, h) = (WIDTH * scale / 96, panel_height() * scale / 96);
        let x = ((anchor.left + anchor.right - width) / 2)
            .max(r.left + 8)
            .min(r.right - width - 8);
        let y = if anchor.bottom <= r.top {
            r.top + 8
        } else {
            r.bottom - h - 8
        };
        SetWindowPos(
            w,
            HWND_TOPMOST,
            x,
            y,
            width,
            h,
            if open { SWP_SHOWWINDOW } else { SWP_NOACTIVATE },
        );
        if open {
            SetForegroundWindow(w);
            SetTimer(w, 2, 30000, None);
            if VIEW.with_borrow(|v| v.notice.is_some()) {
                SetTimer(w, 4, 20000, None);
            }
        }
        InvalidateRect(w, null(), 0);
    }
}
fn scroll(delta: i32) {
    let max = VIEW.with_borrow(|v| v.max_scroll);
    APP.with_borrow_mut(|s| s.scroll = (s.scroll + delta).clamp(0, max));
}
fn key(w: HWND, code: u16) {
    // SAFETY: keyboard messages are handled by the window owner.
    unsafe {
        match code {
            VK_ESCAPE => {
                if VIEW.with_borrow(|v| v.settings) {
                    act(w, 12)
                } else {
                    ShowWindow(w, SW_HIDE);
                }
            }
            VK_RETURN | VK_SPACE => {
                if let Some(id) =
                    VIEW.with_borrow(|v| v.focus.and_then(|i| v.hits.get(i)).map(|h| h.1))
                {
                    act(w, id)
                }
            }
            VK_TAB => {
                let h = panel_height();
                let delta = VIEW.with_borrow_mut(|v| {
                    let len = v.hits.len();
                    if len == 0 {
                        return 0;
                    }
                    let i = if GetKeyState(VK_SHIFT as i32) < 0 {
                        (v.focus.unwrap_or(0) + len - 1) % len
                    } else {
                        v.focus.map_or(0, |i| (i + 1) % len)
                    };
                    v.focus = Some(i);
                    v.hover = None;
                    let (r, id) = v.hits[i];
                    if matches!(id, 1 | 12)
                        || (!v.settings && id == 9 && r.top < HEAD)
                        || (!v.settings && id == 7)
                    {
                        return 0;
                    }
                    let top = if v.settings { 64 } else { HEAD };
                    if r.top < top {
                        r.top - top
                    } else {
                        (r.bottom - h + FOOT).max(0)
                    }
                });
                scroll(delta)
            }
            VK_DOWN => scroll(40),
            VK_UP => scroll(-40),
            VK_NEXT => scroll(180),
            VK_PRIOR => scroll(-180),
            _ => return,
        }
        InvalidateRect(w, null(), 0);
    }
}
unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: dispatched on the window's thread. No pointers from messages are retained.
    unsafe {
        match msg {
            TRAY => match lp as u32 {
                WM_LBUTTONUP | NIN_BALLOONUSERCLICK => {
                    VIEW.with_borrow_mut(|v| v.settings = false);
                    APP.with_borrow_mut(|s| s.scroll = 0);
                    position(w, true)
                }
                WM_RBUTTONUP => menu(w, 11),
                _ => {}
            },
            WM_KEYDOWN => key(w, wp as u16),
            WM_CLOSE => {
                ShowWindow(w, SW_HIDE);
            }
            WM_SHOWWINDOW if wp == 0 => {
                KillTimer(w, 2);
            }
            WM_ACTIVATE if wp & 0xffff == 0 && !VIEW.with_borrow(|v| v.menu) => {
                ShowWindow(w, SW_HIDE);
            }
            WM_DESTROY => {
                tray(w, NIM_DELETE);
                PostQuitMessage(0);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                theme(w);
                tray(w, NIM_MODIFY);
                position(w, false)
            }
            WM_DISPLAYCHANGE => position(w, false),
            network::CHANGED | WM_TIMER => {
                if (msg == network::CHANGED || matches!(wp, 1 | 2 | 3 | 5))
                    && APP.with_borrow_mut(|s| s.connectivity(network::offline()))
                {
                    tray(w, NIM_MODIFY);
                    if wp != 1 {
                        act(w, 1)
                    }
                }
                if wp == 1 {
                    act(w, 1)
                }
                if wp == 3 {
                    if let Some(n) = APP.with_borrow_mut(State::receive) {
                        notify(w, n)
                    }
                    if APP.with_borrow(|s| s.busy.is_none()) {
                        KillTimer(w, 3);
                        if APP.with_borrow(|s| s.refresh_pending) {
                            act(w, 1)
                        }
                        tray(w, NIM_MODIFY);
                        position(w, false);
                    }
                }
                if wp == 4 {
                    KillTimer(w, 4);
                    VIEW.with_borrow_mut(|v| v.notice = None);
                }
                InvalidateRect(w, null(), 0);
            }
            WM_MOUSEWHEEL => {
                scroll(-((wp >> 16) as i16 as i32) / 2);
                InvalidateRect(w, null(), 0);
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let mut r = RECT::default();
                GetClientRect(w, &mut r);
                let pt = POINT {
                    x: (lp as i16 as i32) * WIDTH / r.right.max(1),
                    y: ((lp >> 16) as i16 as i32) * panel_height() / r.bottom.max(1),
                };
                let bottom = panel_height() - FOOT;
                let id = VIEW.with_borrow_mut(|v| {
                    let hit = v.hits.iter().position(|(r, id)| {
                        let header = if v.settings { 64 } else { HEAD };
                        let fixed = matches!(*id, 1 | 9 | 12) || (!v.settings && *id == 7);
                        (fixed || (pt.y >= header && pt.y < bottom)) && PtInRect(r, pt) != 0
                    });
                    if hit != v.hover || v.focus.is_some() {
                        v.hover = hit;
                        v.focus = None;
                        InvalidateRect(w, null(), 0);
                    }
                    hit.map(|i| v.hits[i].1)
                });
                if msg == WM_LBUTTONUP {
                    if let Some(id) = id {
                        act(w, id)
                    }
                } else {
                    SetCursor(LoadCursorW(
                        null_mut(),
                        if id.is_some() { IDC_HAND } else { IDC_ARROW },
                    ));
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: w,
                        dwHoverTime: 0,
                    });
                }
            }
            WM_MOUSELEAVE => {
                VIEW.with_borrow_mut(|v| v.hover = None);
                InvalidateRect(w, null(), 0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(w, &mut ps);
                let mut r = RECT::default();
                GetClientRect(w, &mut r);
                APP.with_borrow_mut(|s| VIEW.with_borrow_mut(|v| draw(dc, r, s, v)));
                EndPaint(w, &ps);
            }
            _ if msg != 0 && msg == VIEW.with_borrow(|v| v.explorer) => tray(w, NIM_ADD),
            _ => return DefWindowProcW(w, msg, wp, lp),
        }
        0
    }
}
pub fn run() {
    let _graphics = paint::GraphicsSession::start();
    // SAFETY: names live through registration and creation; class retains a static callback.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = wide("AiUsageTray.Nico.v1");
        let existing = FindWindowW(name.as_ptr(), null());
        if !existing.is_null() {
            PostMessageW(existing, TRAY, 1, WM_LBUTTONUP as isize);
            return;
        }
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            hIcon: LoadIconW(instance, 1 as _),
            ..Default::default()
        };
        RegisterClassW(&class);
        let w = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name.as_ptr(),
            wide("Vigía").as_ptr(),
            WS_POPUP,
            0,
            0,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if w.is_null() {
            return;
        }
        VIEW.with_borrow_mut(|v| {
            v.explorer = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())
        });
        theme(w);
        let monitor = network::Monitor::listen(w);
        if !monitor.active() {
            SetTimer(w, 5, 15000, None);
        }
        tray(w, NIM_ADD);
        SetTimer(w, 1, 300000, None);
        act(w, 1);
        position(w, !std::env::args_os().any(|arg| arg == "--tray"));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Genera muestras locales de Win32 sin usar datos de cuentas reales"]
    fn preview() {
        let _graphics = paint::GraphicsSession::start();
        let mut s = State {
            data: Settings::default(),
            demo: true,
            busy: None,
            message: "",
            ..Default::default()
        };
        s.data.accounts = s.visible(0);
        let mut google = s.visible(3).remove(0);
        google.email = "Google · CLI".into();
        google.metrics = ["Gemini 7d", "Gemini 5h", "Claude/GPT 7d", "Claude/GPT 5h"]
            .iter()
            .zip([65, 96, 15, 80])
            .map(|(l, n)| (l.to_string(), n, Some(now() + 7450)))
            .collect();
        s.data.google = Some(google);
        let mut kimi = s.visible(2).remove(0);
        kimi.email = "Kimi Code".into();
        kimi.metrics.extend([
            ("Código".into(), 92, None),
            ("5 horas".into(), 100, Some(now() + 1120)),
        ]);
        s.data.kimi = Some(kimi);
        s.demo = false;
        for (name, settings, dark, scale) in [
            ("panel", false, false, 100),
            ("settings", true, true, 100),
            ("night", false, true, 150),
            ("light", true, false, 125),
            ("offline", false, false, 100),
        ] {
            s.offline = name == "offline";
            let mut v = View {
                settings,
                dark,
                ..Default::default()
            };
            let (width, h) = (WIDTH * scale / 100, height(&s, &v) * scale / 100);
            // SAFETY: the DIB remains selected only for the draw; copy pixels before freeing.
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut pixels = null_mut();
                let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
                assert!(!bmp.is_null());
                let prev = SelectObject(dc, bmp);
                draw(dc, rect(0, 0, width, h), &mut s, &mut v);
                GdiFlush();
                fs::write(
                    format!("target/{name}-{width}.bgra"),
                    std::slice::from_raw_parts(pixels.cast::<u8>(), (width * h * 4) as usize),
                )
                .unwrap();
                SelectObject(dc, prev);
                DeleteObject(bmp);
                DeleteDC(dc);
            }
        }
    }
    #[test]
    fn panel_tracks_connections_independently_of_settings() {
        let mut s = State {
            data: Settings::default(),
            demo: false,
            busy: None,
            message: "",
            ..Default::default()
        };
        let mut v = View::default();
        assert!(cards(&s, &v).is_empty());
        s.data.accounts.push(Account {
            id: 11,
            ..Default::default()
        });
        s.data.google = Some(Account {
            id: google::ID,
            status: codex::RECONNECT,
            ..Default::default()
        });
        assert_eq!(cards(&s, &v).len(), 1);
        let compact = height(&s, &v);
        s.data.google.as_mut().unwrap().status = "";
        assert_eq!(cards(&s, &v).len(), 2);
        assert!(height(&s, &v) > compact);
        v.settings = true;
        assert_eq!(height(&s, &v), HEIGHT);
        assert_eq!(s.data.accounts[0].id, 11);
    }
}
