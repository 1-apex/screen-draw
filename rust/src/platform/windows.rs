use std::ffi::c_void;
use std::mem::{offset_of, size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreatePolygonRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn, UpdateWindow, WINDING,
};

use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows_sys::Win32::UI::Controls::{
    ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TTF_ABSOLUTE, TTF_TRACK, TTM_ADDTOOLW,
    TTM_TRACKACTIVATE, TTM_TRACKPOSITION, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, SetCurrentProcessExplicitAppUserModelID, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GWL_EXSTYLE, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    HWND_TOPMOST, IsWindowVisible, LWA_ALPHA, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WM_DISPLAYCHANGE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_sys::core::w;
use winit::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use winit::event_loop::{EventLoopBuilder, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::windows_blur::Blur;
use crate::shape::{Shape, Vec2};
use crate::{Event, log};

pub const START_AT_LOGIN: &str = "Start with Windows";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn hwnd(window: &Window) -> HWND {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
        _ => unreachable!("winit windows on Windows are Win32 windows"),
    }
}

// --- the process ---------------------------------------------------------------------------------

pub fn configure(_: &mut EventLoopBuilder<Event>) {
    // SAFETY: a plain call with a constant string. Failure only affects how the taskbar groups us.
    unsafe { SetCurrentProcessExplicitAppUserModelID(w!("1apex.ScreenDraw")) };
}

pub fn data_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ScreenDraw"))
}

/// Claims the right to be the only running copy, or asks the copy that has it to show itself.
///
/// One named event does both jobs. Creating it is atomic, so two launches at the same instant can't
/// both win. It remembers being set, so the request isn't lost if the other copy is still starting.
/// Windows removes it when the owner exits or crashes.
pub struct Instance(*mut c_void);

impl Instance {
    pub fn claim(name: &str) -> Option<Self> {
        let name = wide(&format!("Local\\{name}"));
        // SAFETY: `name` is null-terminated and outlives the call. The handle is kept until exit.
        unsafe {
            let event = CreateEventW(null(), 0, 0, name.as_ptr());
            if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                SetEvent(event);
                return None;
            }
            Some(Self(event))
        }
    }

    pub fn on_show(&self, show: impl Fn() + Send + 'static) {
        let event = self.0 as usize;
        if event != 0 {
            // SAFETY: the handle is never closed, so it is valid for as long as the thread runs.
            std::thread::spawn(move || {
                while unsafe { WaitForSingleObject(event as _, INFINITE) } == 0 {
                    show();
                }
            });
        }
    }
}

// --- windows -------------------------------------------------------------------------------------

pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_no_redirection_bitmap(true).with_skip_taskbar(true).with_drag_and_drop(false)
}

/// Windows counts everything in pixels, like we do.
pub fn position(at: Vec2, _scale: f32) -> Position {
    PhysicalPosition::new(at[0].round() as i32, at[1].round() as i32).into()
}

pub fn size(size: Vec2, _scale: f32) -> Size {
    PhysicalSize::new(size[0].round() as u32, size[1].round() as u32).into()
}

/// Change extended style bits and check that Windows really applied them.
fn set_style(window: &Window, add: u32, remove: u32) -> Result<(), String> {
    let hwnd = hwnd(window);
    // SAFETY: plain calls on a window this process owns, from the thread that created it.
    let now = unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ((style & !remove) | add) as isize);
        GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32
    };
    if now & add == add && now & remove == 0 {
        Ok(())
    } else {
        Err(format!("window style is {now:#x} after adding {add:#x} and removing {remove:#x}"))
    }
}

pub fn prepare_overlay(window: &Window, events: EventLoopProxy<Event>) -> Result<(), String> {
    set_click_through(window, true)?;
    let events = Box::into_raw(Box::new(events)) as usize; // lives as long as the window: until exit
    // SAFETY: as in `set_style`. A layered window shows nothing until its opacity has been set.
    unsafe {
        if SetLayeredWindowAttributes(hwnd(window), 0, 255, LWA_ALPHA) == 0 {
            return Err("could not set the overlay's opacity".into());
        }
        SetWindowSubclass(hwnd(window), Some(watch_display), 1, events);
    }
    Ok(())
}

/// winit doesn't report resolution changes, so listen for them on the overlay.
unsafe extern "system" fn watch_display(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    events: usize,
) -> LRESULT {
    if message == WM_DISPLAYCHANGE {
        // SAFETY: the pointer leaked by `prepare_overlay`, only ever read.
        let events = unsafe { &*(events as *const EventLoopProxy<Event>) };
        let _ = events.send_event(Event::ScreenChanged);
    }
    // SAFETY: passes the untouched message on, as a subclass must.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// winit's own set_cursor_hittest rewrites the whole style and would drop WS_EX_NOACTIVATE.
pub fn set_click_through(window: &Window, through: bool) -> Result<(), String> {
    let always = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    if through {
        set_style(window, always | WS_EX_TRANSPARENT, 0)
    } else {
        set_style(window, always, WS_EX_TRANSPARENT)
    }
}

/// Not winit's set_visible, for the same reason as `set_click_through`.
pub fn set_visible(window: &Window, visible: bool) {
    // SAFETY: a plain call on a window this process owns.
    unsafe { ShowWindow(hwnd(window), if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// Put a window in front of the others that are always on top, without giving it the keyboard.
pub fn raise(window: &Window) {
    const KEEP: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: a plain call on a window this process owns.
    unsafe { SetWindowPos(hwnd(window), HWND_TOPMOST, 0, 0, 0, 0, KEEP) };
}

/// In physical pixels on the desktop.
pub fn cursor_position() -> Option<Vec2> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` is valid for the call.
    (unsafe { GetCursorPos(&mut at) } != 0).then_some([at.x as f32, at.y as f32])
}

/// Only Macs have a part of the screen cut out.
pub fn notch(_: &MonitorHandle) -> Option<Vec2> {
    None
}

/// The window that had the keyboard before the text tool took it.
pub struct Focus(HWND);

pub fn focus(window: &Window) -> Focus {
    // SAFETY: plain calls. Windows allows it because the user has just clicked on our window.
    unsafe {
        let before = GetForegroundWindow();
        SetForegroundWindow(hwnd(window));
        Focus(before)
    }
}

impl Focus {
    pub fn give_back(self, _: &Window) {
        // SAFETY: Windows checks the handle, in case that window is gone.
        unsafe { SetForegroundWindow(self.0) };
    }
}

/// The blur behind the island, and the holes around the island that clicks go through.
pub struct Glass {
    pub window: Arc<Window>,
    pub problem: Option<String>,
    blur: Option<Blur>,
    ui: Arc<Window>,
}

impl Glass {
    pub fn new(window: Arc<Window>, ui: Arc<Window>, _: &EventLoopProxy<Event>) -> Result<Self, String> {
        set_style(&ui, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, 0)?;
        set_style(&window, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT, 0)?;
        let (blur, problem) = match Blur::new(hwnd(&window)) {
            Ok(blur) => (Some(blur), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let mut glass = Self { window, problem, blur, ui };
        glass.shape(&[], 0.0);
        Ok(glass)
    }

    /// Blur within the shapes and take clicks there, but not above `top`. In pixels of the windows.
    pub fn shape(&mut self, blobs: &[Shape], top: f32) {
        set_region(&self.ui, blobs, 3.0, top);
        // The glass ends just inside the edge that is drawn on top of it.
        let inside: Vec<Shape> = blobs.iter().map(|b| b.grown(-0.7)).collect();
        if let Some(Err(e)) = self.blur.as_mut().map(|blur| blur.shape(&inside, top)) {
            log::write(&format!("the glass effect stopped: {e}"));
            self.blur = None;
        }
    }
}

fn set_region(window: &Window, blobs: &[Shape], grow: f32, top: f32) {
    // SAFETY: every region is deleted here, except the last one, which the window takes over.
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for blob in blobs {
            let points: Vec<POINT> = blob
                .polygon(grow)
                .into_iter()
                .map(|[x, y]| POINT { x: x.round() as i32, y: y.max(top).round() as i32 })
                .collect();
            let region = CreatePolygonRgn(points.as_ptr(), points.len() as i32, WINDING);
            CombineRgn(all, all, region, RGN_OR);
            DeleteObject(region);
        }
        SetWindowRgn(hwnd(window), all, 1);
    }
}

// --- tooltips ------------------------------------------------------------------------------------

/// The system's own tooltip, placed by us because the toolbar's buttons aren't real controls.
pub struct Tooltip {
    tip: HWND,
    owner: HWND,
}

impl Tooltip {
    pub fn new(window: &Window) -> Self {
        let owner = hwnd(window);
        // SAFETY: standard creation of a tooltip control owned by our window, which destroys it.
        let tip = unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES,
            });
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                w!("tooltips_class32"),
                null(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                0,
                0,
                0,
                0,
                owner,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        let this = Self { tip, owner };
        this.send(TTM_ADDTOOLW, 0, "");
        this
    }

    fn send(&self, message: u32, wparam: WPARAM, text: &str) {
        let mut text = wide(text);
        // SAFETY: a zeroed TTTOOLINFOW is valid. `text` outlives the call, and the control copies it.
        unsafe {
            let mut info: TTTOOLINFOW = zeroed();
            // The size without the last field, which every version of the control accepts.
            info.cbSize = offset_of!(TTTOOLINFOW, lpReserved) as u32;
            info.uFlags = TTF_TRACK | TTF_ABSOLUTE;
            info.hwnd = self.owner;
            info.lpszText = text.as_mut_ptr();
            SendMessageW(self.tip, message, wparam, &raw const info as LPARAM);
        }
    }

    /// `at` is the top left corner in physical screen pixels.
    pub fn show(&self, text: &str, at: [i32; 2]) {
        self.send(TTM_UPDATETIPTEXTW, 0, text);
        let packed = (at[1] as u16 as u32) << 16 | at[0] as u16 as u32;
        // SAFETY: a message with no pointers.
        unsafe { SendMessageW(self.tip, TTM_TRACKPOSITION, 0, packed as LPARAM) };
        self.send(TTM_TRACKACTIVATE, 1, text);
        // Paint now: Windows serves our animating windows first, which would leave the tip blank.
        // SAFETY: a plain call.
        unsafe { UpdateWindow(self.tip) };
    }

    pub fn is_shown(&self) -> bool {
        // SAFETY: plain calls; a zeroed RECT is valid.
        unsafe {
            let mut rect: RECT = zeroed();
            GetWindowRect(self.tip, &mut rect);
            IsWindowVisible(self.tip) != 0 && rect.right - rect.left > 20 // wide enough to hold text
        }
    }

    pub fn hide(&self) {
        self.send(TTM_TRACKACTIVATE, 0, "");
    }

    pub const DELAY: Option<Duration> = Some(Duration::from_millis(500));
}

// --- start at login ------------------------------------------------------------------------------

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Screen Draw"; // the same entry as the Python app, which this replaces

/// The per-user "Run" entry in the registry. The key is a parameter so tests can use another one.
pub struct Startup {
    key: Vec<u16>,
    name: Vec<u16>,
}

impl Default for Startup {
    fn default() -> Self {
        Self::at(RUN_KEY)
    }
}

impl Startup {
    fn at(key: &str) -> Self {
        Self { key: wide(key), name: wide(RUN_NAME) }
    }

    fn command() -> Option<String> {
        Some(format!("\"{}\"", std::env::current_exe().ok()?.display()))
    }

    fn entry(&self) -> Option<String> {
        let mut buffer = [0u16; 1024];
        let mut size = size_of_val(&buffer) as u32;
        // SAFETY: strings are null-terminated; Windows writes at most `size` bytes to the buffer.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                self.key.as_ptr(),
                self.name.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        (status == 0).then(|| {
            let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            String::from_utf16_lossy(&buffer[..end])
        })
    }

    /// Does this very program start at login? An entry for another copy doesn't count.
    pub fn is_enabled(&self) -> bool {
        self.entry().is_some_and(|e| Some(e) == Self::command())
    }

    pub fn set(&self, on: bool) -> Result<(), String> {
        // SAFETY: strings are null-terminated and outlive the calls.
        let status = unsafe {
            if on {
                let value = wide(&Self::command().ok_or("could not find out where this program is")?);
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    self.key.as_ptr(),
                    self.name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    size_of_val(&value[..]) as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, self.key.as_ptr(), self.name.as_ptr())
            }
        };
        match status {
            0 => Ok(()),
            code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows_sys::Win32::System::Registry::RegDeleteTreeW;

    use super::*;

    #[test]
    fn the_startup_entry_round_trips() {
        let key = format!(r"Software\ScreenDrawTest{}", std::process::id());
        let startup = Startup::at(&key);
        assert!(!startup.is_enabled());
        startup.set(true).unwrap();
        assert!(startup.is_enabled());
        startup.set(false).unwrap();
        assert!(!startup.is_enabled());
        assert!(startup.set(false).is_err(), "a failure is reported, not swallowed");
        // SAFETY: deletes only the key this test made.
        assert_eq!(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr()) }, 0);
    }

    #[test]
    fn a_second_copy_is_refused_and_the_first_is_told_even_before_it_listens() {
        let name = format!("ScreenDrawTest{}", std::process::id());
        let first = Instance::claim(&name).expect("nobody has it yet");
        assert!(Instance::claim(&name).is_none());
        let (told, heard) = mpsc::channel();
        first.on_show(move || told.send(()).unwrap());
        heard.recv_timeout(Duration::from_secs(5)).expect("the request was lost");
    }
}
