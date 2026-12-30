//! Type-checked from Windows, but not yet run on a Mac.

use std::fs::File;
use std::path::PathBuf;
use std::time::Duration;

use window_vibrancy::{NSVisualEffectMaterial, NSVisualEffectState, apply_vibrancy};
use winit::event_loop::{EventLoopBuilder, EventLoopProxy};
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS};
use winit::window::{Window, WindowAttributes, WindowLevel};

use crate::Event;

pub const START_AT_LOGIN: &str = "Start at Login";

/// Lives in the menu bar, without a Dock icon.
pub fn configure(builder: &mut EventLoopBuilder<Event>) {
    builder.with_activation_policy(ActivationPolicy::Accessory);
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

pub fn attributes(attributes: WindowAttributes, owner: Option<&Window>) -> WindowAttributes {
    // The first click must reach the toolbar and the canvas, not just activate the app.
    attributes.with_accepts_first_mouse(true).with_has_shadow(owner.is_some())
}

pub fn prepare_overlay(window: &Window, _events: EventLoopProxy<Event>) -> Result<(), String> {
    window.set_window_level(WindowLevel::AlwaysOnTop);
    set_click_through(window, true)
}

pub fn set_click_through(window: &Window, through: bool) -> Result<(), String> {
    window.set_cursor_hittest(!through).map_err(|e| e.to_string())
}

pub fn prepare_toolbar(window: &Window) -> Result<(), String> {
    let (material, state) = (NSVisualEffectMaterial::HudWindow, NSVisualEffectState::Active);
    apply_vibrancy(window, material, Some(state), Some(8.0)).map_err(|e| e.to_string())
}

pub fn set_visible(window: &Window, visible: bool) {
    window.set_visible(visible);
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
