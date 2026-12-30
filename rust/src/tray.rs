//! The tray icon (menu bar icon on macOS), its menu, and the global hotkeys.

use std::sync::Arc;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::event_loop::EventLoopProxy;

use crate::platform::START_AT_LOGIN;
use crate::{Event, icons, log};

const ICON_SIZE: u32 = 32;

pub struct Tray {
    show: MenuItem,
    draw: CheckMenuItem,
    startup: CheckMenuItem,
    /// Dropping it removes the icon.
    icon: TrayIcon,
}

impl Tray {
    pub fn new(events: &EventLoopProxy<Event>, starts_at_login: bool) -> Result<Self, String> {
        let show = MenuItem::with_id("show", "Hide toolbar", true, None);
        let draw = CheckMenuItem::with_id("draw", "Draw mode", true, false, None);
        let undo = MenuItem::with_id("undo", "Undo", true, None);
        let clear = MenuItem::with_id("clear", "Clear all", true, None);
        let startup = CheckMenuItem::with_id("startup", START_AT_LOGIN, true, starts_at_login, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);
        let (line1, line2) = (PredefinedMenuItem::separator(), PredefinedMenuItem::separator());
        let menu = Menu::with_items(&[&show, &draw, &undo, &clear, &line1, &startup, &line2, &quit])
            .map_err(|e| e.to_string())?;

        let proxy = events.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            let _ = proxy.send_event(match e.id.0.as_str() {
                "show" => Event::ToggleToolbar,
                "draw" => Event::ToggleDrawing,
                "undo" => Event::Undo,
                "clear" => Event::Clear,
                "startup" => Event::ToggleStartup,
                _ => Event::Quit,
            });
        })));
        let proxy = events.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                let _ = proxy.send_event(Event::ToggleToolbar);
            }
        }));

        let icon =
            Icon::from_rgba(icons::app_icon(ICON_SIZE), ICON_SIZE, ICON_SIZE).map_err(|e| e.to_string())?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Screen Draw")
            .with_icon(icon)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { show, draw, startup, icon })
    }

    /// Make the menu say what is true. Clicking a check item flips it before we even hear of it.
    pub fn sync(&self, toolbar_visible: bool, drawing: bool, starts_at_login: bool) {
        self.show.set_text(if toolbar_visible { "Hide toolbar" } else { "Show toolbar" });
        self.draw.set_checked(drawing);
        self.startup.set_checked(starts_at_login);
    }

    /// Open the menu at the mouse.
    pub fn show_menu(&self) {
        self.icon.show_menu();
    }
}

/// Ctrl+Shift+D (Cmd+Shift+D on a Mac) switches draw mode, Ctrl+Shift+Space brings the disc to the mouse.
/// Keep the result: dropping it frees the keys.
pub fn register_hotkeys(events: EventLoopProxy<Event>) -> global_hotkey::Result<GlobalHotKeyManager> {
    let modifiers =
        Modifiers::SHIFT | if cfg!(target_os = "macos") { Modifiers::META } else { Modifiers::CONTROL };
    let manager = GlobalHotKeyManager::new()?;
    let draw = HotKey::new(Some(modifiers), Code::KeyD);
    let summon = HotKey::new(Some(modifiers), Code::Space);
    for (key, name) in [(draw, "D"), (summon, "Space")] {
        if let Err(e) = manager.register(key) {
            log::write(&format!("the hotkey with {name} is not available: {e}"));
        }
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        let pressed = e.state == HotKeyState::Pressed;
        if e.id == summon.id() {
            let _ = events.send_event(Event::Summon(pressed));
        } else if pressed {
            let _ = events.send_event(Event::Wake);
        }
    }));
    Ok(manager)
}
