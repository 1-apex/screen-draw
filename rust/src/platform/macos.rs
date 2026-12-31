//! Written without a Mac at hand: type-checked from Windows, and only run by the tests on GitHub.

use std::fs::File;
use std::path::PathBuf;
use std::ptr::{NonNull, null_mut};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use block2::RcBlock;
use objc2::ffi::objc_setExceptionPreprocessor;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{AnyThread, ClassType, MainThreadMarker, define_class, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSEventMask, NSImage, NSPanel, NSResponder, NSScreen,
    NSStatusWindowLevel, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{
    NSData, NSException, NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration,
    ns_string,
};
use winit::dpi::{LogicalPosition, LogicalSize, Position, Size};
use winit::event_loop::{EventLoopBuilder, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::platform::macos::{
    ActivationPolicy, EventLoopBuilderExtMacOS, MonitorHandleExtMacOS, WindowAttributesExtMacOS,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use crate::island::SIZE;
use crate::shape::{Shape, Vec2, rasterize};
use crate::{Event, log};

pub const START_AT_LOGIN: &str = "Start at Login";

/// Lives in the menu bar, without a Dock icon.
pub fn configure(builder: &mut EventLoopBuilder<Event>) {
    builder.with_activation_policy(ActivationPolicy::Accessory);
    // SAFETY: the function has the right signature, and passes the exception on to the one before it.
    let before = unsafe { objc_setExceptionPreprocessor(log_exception) };
    let _ = BEFORE.set(before);
}

type OnException = unsafe extern "C" fn(*mut AnyObject) -> *mut AnyObject;

static BEFORE: OnceLock<OnException> = OnceLock::new();

/// Errors in macOS itself would otherwise end the app without saying why.
unsafe extern "C" fn log_exception(exception: *mut AnyObject) -> *mut AnyObject {
    // SAFETY: the system calls this with the exception that is being thrown.
    if let Some(exception) = unsafe { exception.as_ref() }.and_then(|e| e.downcast_ref::<NSException>()) {
        let reason = exception.reason().map(|r| r.to_string()).unwrap_or_default();
        log::write(&format!("macOS reported {}: {reason}", exception.name()));
    }
    match BEFORE.get() {
        // SAFETY: it was the system's own function for this.
        Some(before) => unsafe { before(exception) },
        None => exception,
    }
}

fn library() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library"))
}

pub fn data_dir() -> Option<PathBuf> {
    Some(library()?.join("Application Support/ScreenDraw"))
}

/// Holds a lock on a file, which the system releases when the app exits or crashes.
pub struct Instance(#[allow(dead_code)] Option<File>);

impl Instance {
    pub fn claim(name: &str) -> Option<Self> {
        let open = || {
            let dir = data_dir()?;
            std::fs::create_dir_all(&dir).ok()?;
            File::create(dir.join(name)).ok()
        };
        match open() {
            Some(file) => match file.try_lock() {
                Err(std::fs::TryLockError::WouldBlock) => None,
                _ => Some(Self(Some(file))),
            },
            None => Some(Self(None)), // no lock is better than no app
        }
    }

    /// Not done on macOS: a second launch just exits.
    pub fn on_show(&self, _show: impl Fn() + Send + 'static) {}
}

pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    // The first click must reach the island and the canvas, not just activate the app.
    attributes.with_accepts_first_mouse(true).with_has_shadow(false)
}

/// Places on the desktop are pixels to us, but points to macOS, which would convert them with the scale
/// of the screen that the window comes from.
pub fn position(at: Vec2, scale: f32) -> Position {
    LogicalPosition::new(at[0] / scale, at[1] / scale).into()
}

pub fn size(size: Vec2, scale: f32) -> Size {
    LogicalSize::new(size[0] / scale, size[1] / scale).into()
}

define_class!(
    /// A window that can be used while another app stays the active one. winit can only make the normal
    /// kind, so ours change their class after they are created.
    // SAFETY: NSPanel may be subclassed. This adds no fields and does not implement Drop.
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[name = "ScreenDrawPanel"]
    struct Panel;

    impl Panel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

fn view(window: &Window) -> Result<&NSView, String> {
    match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
        // SAFETY: the view lives as long as the window, and everything here is on the main thread.
        RawWindowHandle::AppKit(handle) => Ok(unsafe { handle.ns_view.cast::<NSView>().as_ref() }),
        _ => Err("this is not a Mac window".into()),
    }
}

fn native(window: &Window) -> Result<Retained<NSWindow>, String> {
    view(window)?.window().ok_or_else(|| "the view is not in a window".into())
}

/// Float above everything on every space, also next to apps in full screen, without becoming active.
fn make_panel(window: &Window, above_menu_bar: isize) -> Result<(), String> {
    let native = native(window)?;
    let class = Panel::class();
    if class.instance_size() > native.class().instance_size() {
        return Err("this version of macOS has a different kind of panel".into());
    }
    // winit's delegate observes this property. Observing works by changing the class as well, so it has
    // to end before our change and start again after it, or macOS stops the app when the window closes.
    let delegate = native.delegate().ok_or("the window has no delegate")?;
    let delegate: &AnyObject = (*delegate).as_ref();
    let delegate: &NSObject = delegate.downcast_ref().ok_or("the delegate is not an object")?;
    let property = ns_string!("effectiveAppearance");
    let options = NSKeyValueObservingOptions::New | NSKeyValueObservingOptions::Old;
    // SAFETY: the delegate is registered like this when winit makes a window, and removes itself in the end.
    // The new class has the same superclass and, as checked, needs no more memory.
    unsafe {
        native.removeObserver_forKeyPath(delegate, property);
        AnyObject::set_class(&native, class);
        native.addObserver_forKeyPath_options_context(delegate, property, options, null_mut());
    }
    // SAFETY: it is one now.
    let panel: Retained<NSPanel> = unsafe { Retained::cast_unchecked(native) };
    panel.setStyleMask(panel.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setHidesOnDeactivate(false);
    panel.setLevel(NSStatusWindowLevel + above_menu_bar);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    Ok(())
}

pub fn prepare_overlay(window: &Window, _: EventLoopProxy<Event>) -> Result<(), String> {
    make_panel(window, 0)?;
    set_click_through(window, true)
}

pub fn set_click_through(window: &Window, through: bool) -> Result<(), String> {
    window.set_cursor_hittest(!through).map_err(|e| e.to_string())
}

pub fn set_visible(window: &Window, visible: bool) {
    match native(window) {
        Ok(native) if visible => native.orderFrontRegardless(),
        Ok(native) => native.orderOut(None),
        Err(_) => {}
    }
}

/// Not needed: the levels of our windows keep them in order.
pub fn raise(_: &Window) {}

/// In the same coordinates as the positions of monitors: pixels from the top left.
pub fn cursor_position() -> Option<Vec2> {
    let screens = NSScreen::screens(MainThreadMarker::new()?);
    let at = NSEvent::mouseLocation();
    let top = screens.firstObject()?.frame().size.height;
    let inside = |s: &NSScreen| {
        let f = s.frame();
        (f.origin.x..=f.origin.x + f.size.width).contains(&at.x)
            && (f.origin.y..=f.origin.y + f.size.height).contains(&at.y)
    };
    let scale = screens.iter().find(|s| inside(s))?.backingScaleFactor();
    Some([(at.x * scale) as f32, ((top - at.y) * scale) as f32])
}

/// Width and height of what is cut out of the top of the screen, in points.
pub fn notch(monitor: &MonitorHandle) -> Option<Vec2> {
    // SAFETY: winit returns a valid screen, which AppKit keeps while it is connected.
    let screen = unsafe { monitor.ns_screen()?.cast::<NSScreen>().as_ref()? };
    if !screen.respondsToSelector(sel!(safeAreaInsets)) {
        return None; // before macOS 12, when no Mac had one
    }
    let height = screen.safeAreaInsets().top;
    let beside = screen.auxiliaryTopLeftArea().size.width + screen.auxiliaryTopRightArea().size.width;
    let width = screen.frame().size.width - beside;
    (height > 0.0 && beside > 0.0).then_some([width as f32, height as f32])
}

/// Our windows can have the keyboard while another app stays active, so there is nothing to remember.
pub struct Focus;

pub fn focus(window: &Window) -> Focus {
    if let Ok(native) = native(window) {
        native.makeKeyWindow();
    }
    Focus
}

impl Focus {
    pub fn give_back(self, window: &Window) {
        set_visible(window, false);
        set_visible(window, true);
    }
}

/// The blur behind the island.
pub struct Glass {
    pub window: Arc<Window>,
    pub problem: Option<String>,
    blur: Option<Retained<NSVisualEffectView>>,
    monitors: Vec<Retained<AnyObject>>,
}

impl Glass {
    pub fn new(window: Arc<Window>, ui: Arc<Window>, events: &EventLoopProxy<Event>) -> Result<Self, String> {
        make_panel(&window, 1)?;
        make_panel(&ui, 2)?;
        set_click_through(&window, true)?;
        set_click_through(&ui, true)?;
        let main = MainThreadMarker::new().ok_or("not on the main thread")?;
        let parent = view(&window)?;
        let blur = NSVisualEffectView::initWithFrame(main.alloc(), parent.bounds());
        blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
        blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        blur.setState(NSVisualEffectState::Active);
        blur.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        parent.addSubview(&blur);
        let mut glass = Self { window, problem: None, blur: Some(blur), monitors: watch_pointer(events) };
        glass.shape(&[], 0.0);
        Ok(glass)
    }

    /// Cut the glass to the shapes, leaving out everything above `top`. In pixels of the window.
    pub fn shape(&mut self, blobs: &[Shape], top: f32) {
        let Some(blur) = &self.blur else { return };
        let k = 1.0 / self.window.scale_factor() as f32;
        let blobs: Vec<Shape> = blobs.iter().map(|b| b.scaled(k).grown(-0.5)).collect();
        let (width, height) = (SIZE[0] as u32, SIZE[1] as u32);
        let mut pixels = rasterize(&blobs, width, height);
        pixels[..((top * k) as u32 * width * 4) as usize].fill(0);
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fastest);
        if encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).is_ok() {
            let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&file));
            blur.setMaskImage(image.as_deref());
        }
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        for monitor in &self.monitors {
            // SAFETY: these came from the functions that add monitors.
            unsafe { NSEvent::removeMonitor(monitor) };
        }
    }
}

/// A window on macOS either gets all clicks or none. So follow the mouse everywhere, and let the island
/// have clicks only while the mouse is on it.
fn watch_pointer(events: &EventLoopProxy<Event>) -> Vec<Retained<AnyObject>> {
    let mask = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged;
    let proxy = events.clone();
    let elsewhere = RcBlock::new(move |_: NonNull<NSEvent>| {
        let _ = proxy.send_event(Event::PointerMoved);
    });
    let proxy = events.clone();
    let here = RcBlock::new(move |event: NonNull<NSEvent>| {
        let _ = proxy.send_event(Event::PointerMoved);
        event.as_ptr()
    });
    let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &elsewhere);
    // SAFETY: the block returns the event that it was given.
    let local = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &here) };
    global.into_iter().chain(local).collect()
}

/// Not done on macOS yet.
pub struct Tooltip;

impl Tooltip {
    pub const DELAY: Option<Duration> = None;

    pub fn new(_: &Window) -> Self {
        Self
    }

    pub fn show(&self, _text: &str, _at: [i32; 2]) {}

    pub fn is_shown(&self) -> bool {
        true
    }

    pub fn hide(&self) {}
}

/// A launch agent: a small file that tells macOS to start the app at login.
pub struct Startup {
    file: Option<PathBuf>,
}

impl Default for Startup {
    fn default() -> Self {
        Self { file: library().map(|l| l.join("LaunchAgents/com.1apex.screendraw.plist")) }
    }
}

impl Startup {
    fn contents() -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        let exe = exe.to_str()?.replace('&', "&amp;").replace('<', "&lt;");
        Some(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.1apex.screendraw</string>
<key>ProgramArguments</key><array><string>{exe}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
        ))
    }

    pub fn is_enabled(&self) -> bool {
        let entry = self.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        entry.is_some() && entry == Self::contents()
    }

    pub fn set(&self, on: bool) -> Result<(), String> {
        let file = self.file.as_ref().ok_or("no home folder")?;
        if !on {
            return std::fs::remove_file(file).map_err(|e| e.to_string());
        }
        let contents = Self::contents().ok_or("could not find out where this program is")?;
        std::fs::create_dir_all(file.parent().expect("it is in LaunchAgents")).map_err(|e| e.to_string())?;
        std::fs::write(file, contents).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_is_refused_until_the_first_is_gone() {
        let name = format!("test-{}.lock", std::process::id());
        let first = Instance::claim(&name).expect("nobody has it yet");
        let second = Instance::claim(&name).is_some();
        drop(first);
        let third = Instance::claim(&name).is_some();
        std::fs::remove_file(data_dir().unwrap().join(&name)).unwrap();
        assert!(!second && third);
    }

    #[test]
    fn the_launch_agent_round_trips() {
        let dir = std::env::temp_dir().join(format!("screen-draw-agent-test-{}", std::process::id()));
        let startup = Startup { file: Some(dir.join("agent.plist")) };
        assert!(!startup.is_enabled());
        startup.set(true).unwrap();
        assert!(startup.is_enabled());
        startup.set(false).unwrap();
        assert!(!startup.is_enabled());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
