//! The tray icon (menu bar icon on macOS), its menu, and the global hotkey.

use std::sync::Arc;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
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
    /// Dropping these removes the icon and the hotkey.
    _icon: TrayIcon,
    _hotkey: Option<GlobalHotKeyManager>,
}

impl Tray {
    pub fn new(events: &EventLoopProxy<Event>, starts_at_login: bool) -> Result<Self, String> {
        let hotkey = register_hotkey(events.clone())
            .inspect_err(|e| log::write(&format!("the hotkey is not available: {e}")))
            .ok();
        let shortcut =
            hotkey.as_ref().map(|_| Accelerator::new(Modifiers::CONTROL | Modifiers::ALT, Code::KeyD));

        let show = MenuItem::with_id("show", "Hide toolbar", true, None);
        let draw = CheckMenuItem::with_id("draw", "Draw mode", true, false, shortcut);
        let clear = MenuItem::with_id("clear", "Clear all", true, None);
        let startup = CheckMenuItem::with_id("startup", START_AT_LOGIN, true, starts_at_login, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);
        let (line1, line2) = (PredefinedMenuItem::separator(), PredefinedMenuItem::separator());
        let menu = Menu::with_items(&[&show, &draw, &clear, &line1, &startup, &line2, &quit])
            .map_err(|e| e.to_string())?;

        let proxy = events.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            let _ = proxy.send_event(match e.id.0.as_str() {
                "show" => Event::ToggleToolbar,
                "draw" => Event::ToggleDrawing,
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
        Ok(Self { show, draw, startup, _icon: icon, _hotkey: hotkey })
    }

    /// Make the menu say what is true. Clicking a check item flips it before we even hear of it.
    pub fn sync(&self, toolbar_visible: bool, drawing: bool, starts_at_login: bool) {
        self.show.set_text(if toolbar_visible { "Hide toolbar" } else { "Show toolbar" });
        self.draw.set_checked(drawing);
        self.startup.set_checked(starts_at_login);
    }
}

fn register_hotkey(events: EventLoopProxy<Event>) -> global_hotkey::Result<GlobalHotKeyManager> {
    use global_hotkey::hotkey::{Code, Modifiers};
    let manager = GlobalHotKeyManager::new()?;
    manager.register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD))?;
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = events.send_event(Event::ToggleDrawing);
        }
    }));
    Ok(manager)
}
