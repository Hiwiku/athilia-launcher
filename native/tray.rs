use crate::{Ui, UiSender};
use std::sync::OnceLock;
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
static EVENTS: OnceLock<UiSender> = OnceLock::new();
const CALLBACK: u32 = WM_APP + 810;
fn icon(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as _,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: CALLBACK,
        ..Default::default()
    };
    data.hIcon = unsafe { LoadIconW(GetModuleHandleW(std::ptr::null()), 1usize as _) };
    for (a, b) in data.szTip.iter_mut().zip("Athilia Launcher".encode_utf16()) {
        *a = b;
    }
    data
}
unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    restart: usize,
) -> LRESULT {
    unsafe {
        if msg == restart as u32 && restart != 0 {
            Shell_NotifyIconW(NIM_ADD, &icon(hwnd));
        }
        if msg == WM_DESTROY {
            Shell_NotifyIconW(NIM_DELETE, &icon(hwnd));
        }
        if msg == CALLBACK {
            let action = match lp as u32 {
                WM_LBUTTONUP => 1,
                WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    AppendMenuW(menu, MF_STRING, 1, w!("Открыть Athilia"));
                    AppendMenuW(menu, MF_STRING, 2, w!("Выйти"));
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    let selected = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        std::ptr::null(),
                    );
                    DestroyMenu(menu);
                    selected
                }
                _ => 0,
            };
            if let Some(send) = EVENTS.get() {
                match action {
                    1 => send(Ui::Restore),
                    2 => send(Ui::Quit),
                    _ => (),
                }
            }
            return 0;
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
pub fn install(window: &tao::window::Window, events: UiSender) {
    use tao::platform::windows::WindowExtWindows;
    let hwnd = window.hwnd() as HWND;
    let _ = EVENTS.set(events);
    unsafe {
        let data = icon(hwnd);
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as _, data.hIcon as _);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as _, data.hIcon as _);
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        if SetWindowSubclass(hwnd, Some(callback), 1, restart as _) != 0 {
            Shell_NotifyIconW(NIM_ADD, &data);
        }
    }
}
