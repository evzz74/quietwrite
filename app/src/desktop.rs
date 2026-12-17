use harper_core::{linting::LintGroup, spell::FstDictionary, Dialect};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::*,
        Mutex,
    },
    thread,
    time::Duration,
};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Com::*,
        UI::{
            Accessibility::*, Input::KeyboardAndMouse::GetAsyncKeyState, Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
const TRAY: u32 = WM_APP + 61;
const RESULT: u32 = TRAY + 1;
const RESTORE: u32 = TRAY + 2;
const DISMISS: u32 = TRAY + 3;
pub static ENABLED: AtomicBool = AtomicBool::new(true);
static READY: AtomicBool = AtomicBool::new(false);
static RESTART: AtomicU32 = AtomicU32::new(0);
struct Preview {
    text: String,
    label: String,
    point: POINT,
}
static NEXT: Mutex<Option<Preview>> = Mutex::new(None);
thread_local! {static CURRENT:std::cell::RefCell<Option<String>>=Default::default();static POP:std::cell::Cell<HWND>=Default::default();static IMPORT:std::cell::RefCell<Option<Sender<String>>>=Default::default();}
unsafe fn icon(h: HWND, op: NOTIFY_ICON_MESSAGE) -> bool {
    let mut i = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as _,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        ..Default::default()
    };
    let mut pixels = [0xff007461u32; 1024];
    for x in 6i32..26 {
        let y = if x < 13 { x + 1 } else { 27 - x };
        for j in 0..4 {
            pixels[((y + j) * 32 + x) as usize] = 0xffffffff;
        }
    }
    i.hIcon = CreateIcon(
        None,
        32,
        32,
        1,
        32,
        [0u8; 128].as_ptr(),
        pixels.as_ptr().cast(),
    )
    .unwrap_or_default();
    for (a, b) in i
        .szTip
        .iter_mut()
        .zip("QuietWrite · 左键打开，右键设置划选校对或退出".encode_utf16())
    {
        *a = b;
    }
    let ok = Shell_NotifyIconW(op, &i).as_bool();
    let _ = DestroyIcon(i.hIcon);
    ok
}
unsafe fn dismiss() {
    CURRENT.with(|s| s.borrow_mut().take());
    let old = POP.with(|v| v.replace(HWND::default()));
    if !old.is_invalid() {
        let _ = DestroyWindow(old);
    }
}
unsafe extern "system" fn click(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    if m == WM_LBUTTONUP || m == WM_TIMER && w.0 == 99 {
        if m == WM_LBUTTONUP {
            if let Some(text) = CURRENT.with(|s| s.borrow_mut().take()) {
                IMPORT.with(|s| {
                    if let Some(tx) = s.borrow().as_ref() {
                        let _ = tx.send(text);
                    }
                });
                restore(parent);
            }
        }
        dismiss();
        return LRESULT(0);
    }
    DefSubclassProc(h, m, w, l)
}
unsafe fn popup(root: HWND) {
    dismiss();
    let Some(v) = NEXT.lock().unwrap().take() else {
        return;
    };
    let p = v.point;
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    if !GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
        return;
    }
    let r = info.rcWork;
    let scale = windows::Win32::UI::HiDpi::GetDpiForWindow(GetForegroundWindow()).max(96) as i32;
    let (width, height) = (340 * scale / 96, 84 * scale / 96);
    let x = (p.x + 10).min(r.right - width).max(r.left);
    let y = if p.y + height + 20 < r.bottom {
        p.y + 18
    } else {
        p.y - height - 10
    };
    if let Ok(h) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        w!("BUTTON"),
        &HSTRING::from(&v.label),
        WS_POPUP | WINDOW_STYLE(BS_MULTILINE as u32),
        x,
        y,
        width,
        height,
        None,
        None,
        None,
        None,
    ) {
        CURRENT.with(|s| *s.borrow_mut() = Some(v.text));
        POP.with(|a| a.set(h));
        let _ = SetWindowSubclass(h, Some(click), 1, root.0 as usize);
        SetTimer(h, 99, 10000, None);
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
}
pub fn restore(id: usize) {
    if id != 0 {
        unsafe {
            let _ = PostMessageW(HWND(id as _), RESTORE, WPARAM(0), LPARAM(0));
        }
    }
}
unsafe extern "system" fn proc(
    h: HWND,
    m: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if m != 0 && m == RESTART.load(Relaxed) {
        let ok = icon(h, NIM_ADD);
        READY.store(ok, Relaxed);
        if !ok {
            restore(h.0 as usize);
        }
    }
    match m {
        WM_CLOSE if READY.load(Relaxed) => {
            let _ = ShowWindow(h, SW_HIDE);
        }
        RESTORE => {
            dismiss();
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
            let _ = InvalidateRect(h, None, false);
        }
        RESULT => {
            if ENABLED.load(Relaxed) {
                popup(h)
            }
        }
        DISMISS => {
            dismiss();
            NEXT.lock().unwrap().take();
        }
        TRAY => match lp.0 as u32 {
            WM_LBUTTONUP => restore(h.0 as usize),
            WM_RBUTTONUP => {
                if let Ok(menu) = CreatePopupMenu() {
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    let _ = SetForegroundWindow(h);
                    let _ = AppendMenuW(menu, MF_STRING, 1, w!("打开 QuietWrite"));
                    let _ = AppendMenuW(
                        menu,
                        if ENABLED.load(Relaxed) {
                            MF_CHECKED
                        } else {
                            MF_STRING
                        },
                        2,
                        w!("离线划选校对"),
                    );
                    let _ = AppendMenuW(menu, MF_STRING, 3, w!("退出"));
                    let action =
                        TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, None)
                            .0;
                    let _ = DestroyMenu(menu);
                    match action {
                        1 => restore(h.0 as usize),
                        2 => {
                            ENABLED.fetch_xor(true, Relaxed);
                            dismiss();
                        }
                        3 => {
                            READY.store(false, Relaxed);
                            let _ = ShowWindow(h, SW_SHOWNA);
                            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        },
        WM_DESTROY => {
            dismiss();
            icon(h, NIM_DELETE);
            return DefSubclassProc(h, m, wp, lp);
        }
        _ => return DefSubclassProc(h, m, wp, lp),
    }
    LRESULT(0)
}
// Some legacy Windows Edit controls do not expose TextPattern.
unsafe fn legacy_edit(p: POINT) -> Option<String> {
    let h = WindowFromPoint(p);
    let mut class = [0u16; 32];
    let n = GetClassNameW(h, &mut class);
    if n != 4
        || !String::from_utf16_lossy(&class[..4]).eq_ignore_ascii_case("Edit")
        || GetWindowLongW(h, GWL_STYLE) & ES_PASSWORD as i32 != 0
    {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id() || GetAncestor(h, GA_ROOT) != GetForegroundWindow() {
        return None;
    }
    let send = |m, w, l| {
        let mut result = 0;
        (SendMessageTimeoutW(
            h,
            m,
            WPARAM(w),
            LPARAM(l),
            SMTO_ABORTIFHUNG,
            150,
            Some(&mut result),
        )
        .0 != 0)
            .then_some(result)
    };
    let span = send(0xb0, 0, 0)?;
    let start = span & 65535;
    let end = (span >> 16) & 65535;
    if end <= start || end > 12000 || send(WM_GETTEXTLENGTH, 0, 0)? > 12000 {
        return None;
    }
    let mut buf = vec![0u16; 12001];
    let n = send(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)?;
    if n < end || send(0xb0, 0, 0)? != span {
        return None;
    }
    let text = String::from_utf16(&buf[start..end]).ok()?;
    text.bytes()
        .any(|b| b.is_ascii_alphabetic())
        .then_some(text)
}
unsafe fn selection(a: &IUIAutomation, p: POINT) -> Option<String> {
    let focused = a.GetFocusedElement().ok()?;
    if focused.CurrentIsPassword().ok()?.as_bool()
        || focused.CurrentProcessId().ok()? as u32 == std::process::id()
    {
        return None;
    }
    for e in [a.ElementFromPoint(p).ok(), Some(focused)]
        .into_iter()
        .flatten()
    {
        if e.CurrentIsPassword().ok()?.as_bool()
            || e.CurrentProcessId().ok()? as u32 == std::process::id()
        {
            return None;
        }
        let Ok(pattern) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            continue;
        };
        let ranges = pattern.GetSelection().ok()?;
        if ranges.Length().ok()? != 1 {
            continue;
        }
        let text = ranges.GetElement(0).ok()?.GetText(12001).ok()?;
        if text.len() > 12000 {
            return None;
        }
        let s = text.to_string();
        if s.bytes().any(|b| b.is_ascii_alphabetic()) {
            return Some(s);
        }
    }
    None
}
unsafe fn watch(root: HWND) {
    if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
        return;
    }
    let Ok(a): windows::core::Result<IUIAutomation> =
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    else {
        return;
    };
    let mut start: Option<POINT> = None;
    let mut group = None;
    loop {
        thread::sleep(Duration::from_millis(35));
        if !ENABLED.load(Relaxed) {
            start = None;
            continue;
        }
        let down = GetAsyncKeyState(1) < 0;
        if down == start.is_some() {
            continue;
        }
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() {
            continue;
        }
        if down {
            start = Some(p);
            let mut pid = 0;
            GetWindowThreadProcessId(WindowFromPoint(p), Some(&mut pid));
            if pid != std::process::id() {
                let _ = PostMessageW(root, DISMISS, WPARAM(0), LPARAM(0));
            }
            continue;
        }
        let from = start.take().unwrap();
        if p.x.abs_diff(from.x) + p.y.abs_diff(from.y) < 5 {
            continue;
        }
        let fg = GetForegroundWindow();
        thread::sleep(Duration::from_millis(100));
        if GetForegroundWindow() != fg || GetAsyncKeyState(1) < 0 {
            continue;
        }
        let Some(text) = selection(&a, p).or_else(|| legacy_edit(p)) else {
            continue;
        };
        let notes = crate::engine::check(
            group.get_or_insert_with(|| {
                LintGroup::new_curated(FstDictionary::curated(), Dialect::American)
            }),
            &text,
        );
        let label = match notes.first() {
            Some(n) => format!(
                "{} 条建议 · {}",
                notes.len(),
                n.fixes
                    .first()
                    .map(|f| format!(
                        "{} → {}",
                        &text[n.start..n.end],
                        if f.is_empty() { "删除" } else { f }
                    ))
                    .unwrap_or_else(|| n.msg.clone())
                    .replace('&', "&&")
                    .chars()
                    .take(32)
                    .collect::<String>()
            ),
            None => "未发现英文问题".into(),
        };
        if fg != GetForegroundWindow() || !ENABLED.load(Relaxed) {
            continue;
        }
        *NEXT.lock().unwrap() = Some(Preview {
            text,
            label: format!("{label}\n点击打开校对稿"),
            point: p,
        });
        let _ = PostMessageW(root, RESULT, WPARAM(0), LPARAM(0));
    }
}
pub fn install(cc: &eframe::CreationContext, tx: Sender<String>) -> usize {
    let Ok(handle) = cc.window_handle() else {
        return 0;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return 0;
    };
    let id = raw.hwnd.get() as usize;
    unsafe {
        let h = HWND(id as _);
        if !SetWindowSubclass(h, Some(proc), 1, 0).as_bool() {
            return 0;
        }
        RESTART.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        READY.store(icon(h, NIM_ADD), Relaxed);
        IMPORT.with(|s| *s.borrow_mut() = Some(tx));
        thread::spawn(move || watch(HWND(id as _)));
    }
    id
}
pub fn ready() -> bool {
    READY.load(Relaxed)
}
