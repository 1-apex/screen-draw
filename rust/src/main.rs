//! Screen Draw: draw on top of anything on your screen, then click straight through it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod art;
mod font;
mod gpu;
mod icons;
mod ink;
mod island;
mod log;
mod pane;
mod platform;
mod shape;
mod tray;

use std::sync::Arc;
use std::time::{Duration, Instant};

use global_hotkey::GlobalHotKeyManager;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{CursorIcon, CustomCursor, Window, WindowAttributes, WindowId, WindowLevel};

use anim::Spring;
use font::Font;
use gpu::Gpu;
use ink::{Brush, ERASER_RADIUS, HIGHLIGHTER_SCALE, Ink, Tool};
use island::{CENTER, Command, Island, Item, Mode, SIZE, TOP};
use pane::{Pane, Pointer};
use platform::{Focus, Glass, Instance, Startup, Tooltip};
use shape::{Shape, Vec2, white};
use tray::Tray;

const USAGE: &str = "usage: ScreenDraw [--version | --self-test | --exit-after <seconds>]";
/// How far to pull the pill, in logical pixels, before it comes off the edge of the screen.
const DETACH: f32 = 44.0;
/// A disc that is dropped closer than this to the top of a screen becomes a pill again.
const DOCK: f32 = 84.0;
/// Holding the summon hotkey for longer than this means: gone when released.
const HOLD: Duration = Duration::from_millis(350);

/// Things that reach the app from outside its windows.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    ShowToolbar,
    ToggleToolbar,
    ToggleDrawing,
    ToggleStartup,
    /// The hotkey for draw mode.
    Wake,
    /// The hotkey for the disc went down or came up.
    Summon(bool),
    Undo,
    Clear,
    ScreenChanged,
    /// macOS: the mouse moved, perhaps over another app.
    #[cfg_attr(windows, allow(dead_code))]
    PointerMoved,
    Quit,
}

/// One monitor, with the transparent window that covers it and what is drawn on it.
struct Screen {
    pane: Pane,
    ink: Ink,
    monitor: MonitorHandle,
    origin: Vec2,
    size: Vec2,
    scale: f32,
    /// False while the monitor is unplugged. Its drawings come back with it.
    present: bool,
}

struct Drag {
    /// Where the mouse was when the button went down.
    start: Vec2,
    /// What the mouse holds on to, relative to the window.
    grab: Vec2,
    moving: bool,
}

struct App {
    gpu: Gpu,
    screens: Vec<Screen>,
    /// The screen that has the pill.
    home: usize,
    ui: Pane,
    glass: Glass,
    /// Physical pixels per logical pixel of the island, and the place of its window.
    scale: f32,
    at: [Spring; 2],
    island: Island,
    blobs: Vec<Shape>,
    font: Font,
    tray: Option<Tray>,
    _hotkeys: Option<GlobalHotKeyManager>,
    startup: Startup,
    tooltip: Tooltip,
    tip: Option<(Item, Instant, bool)>,
    pressed: Option<Item>,
    drag: Option<Drag>,
    /// The screen being drawn on while the button is down.
    stroke: Option<usize>,
    typing: Option<(usize, Focus)>,
    summoned: Option<Instant>,
    /// When to put our windows in front again.
    raise_at: Option<Instant>,
    /// For each action, the screens it changed.
    history: Vec<Vec<usize>>,
    shapes: Vec<Shape>,
    events: EventLoopProxy<Event>,
}

fn ui_size(scale: f32) -> Vec2 {
    SIZE.map(|v| (v * scale).round())
}

/// Position, size and scale of a monitor.
fn area(monitor: &MonitorHandle) -> (Vec2, Vec2, f32) {
    let (at, size) = (monitor.position(), monitor.size());
    ([at.x as f32, at.y as f32], [size.width as f32, size.height as f32], monitor.scale_factor() as f32)
}

fn resize(window: &Window, size: Vec2, scale: f32) {
    if window.inner_size() != PhysicalSize::new(size[0] as u32, size[1] as u32) {
        let _ = window.request_inner_size(platform::size(size, scale));
    }
}

fn window(title: &str, visible: bool) -> WindowAttributes {
    Window::default_attributes()
        .with_title(title)
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_active(false)
        .with_visible(visible)
        .with_window_level(WindowLevel::AlwaysOnTop)
}

fn create(event_loop: &ActiveEventLoop, attributes: WindowAttributes) -> Result<Arc<Window>, String> {
    event_loop.create_window(platform::attributes(attributes)).map(Arc::new).map_err(|e| e.to_string())
}

fn cover(
    event_loop: &ActiveEventLoop,
    events: &EventLoopProxy<Event>,
    monitor: &MonitorHandle,
) -> Result<Arc<Window>, String> {
    let (at, size, scale) = area(monitor);
    let attributes = window("Screen Draw overlay", true)
        .with_position(platform::position(at, scale))
        .with_inner_size(platform::size(size, scale));
    let window = create(event_loop, attributes)?;
    platform::prepare_overlay(&window, events.clone())?;
    Ok(window)
}

impl Screen {
    fn new(pane: Pane, monitor: MonitorHandle) -> Self {
        let mut screen = Self {
            pane,
            ink: Ink::default(),
            origin: [0.0; 2],
            size: [0.0; 2],
            scale: 1.0,
            present: true,
            monitor: monitor.clone(),
        };
        screen.fit(monitor);
        screen
    }

    fn fit(&mut self, monitor: MonitorHandle) {
        (self.origin, self.size, self.scale) = area(&monitor);
        self.monitor = monitor;
        let window = &self.pane.window;
        window.set_outer_position(platform::position(self.origin, self.scale));
        resize(window, self.size, self.scale);
        self.pane.redraw();
    }

    /// How far a point is outside of this screen.
    fn distance(&self, p: Vec2) -> f32 {
        let half = self.size.map(|v| v / 2.0);
        Shape::rect([self.origin[0] + half[0], self.origin[1] + half[1]], half, 0.0, white(1.0)).distance(p)
    }
}

impl App {
    fn new(event_loop: &ActiveEventLoop, events: &EventLoopProxy<Event>) -> Result<Self, String> {
        let primary = event_loop.primary_monitor();
        let mut monitors: Vec<MonitorHandle> = event_loop.available_monitors().collect();
        monitors.sort_by_key(|m| Some(m) != primary.as_ref());
        let first = monitors.first().ok_or("no screen found")?;
        let overlay = cover(event_loop, events, first)?;
        let (gpu, canvas) = Gpu::new(overlay.clone())?;
        let mut screens = vec![Screen::new(Pane::new(overlay, canvas), first.clone())];
        for monitor in &monitors[1..] {
            let overlay = cover(event_loop, events, monitor)?;
            let canvas = gpu.canvas(overlay.clone())?;
            screens.push(Screen::new(Pane::new(overlay, canvas), monitor.clone()));
        }

        let scale = screens[0].scale;
        let place = |a: WindowAttributes| {
            let at = platform::position(screens[0].origin, scale);
            a.with_position(at).with_inner_size(platform::size(ui_size(scale), scale))
        };
        // The glass is a window of its own, below the one that draws. That one can then draw a smooth
        // edge over the hard edge that the system gives to glass.
        let glass = create(event_loop, place(window("Screen Draw glass", false)))?;
        let ui = create(event_loop, place(window("Screen Draw toolbar", false)))?;
        let mut island = Island::new();
        let glass = Glass::new(glass, ui.clone(), events)?;
        if let Some(problem) = &glass.problem {
            log::write(&format!("the glass effect is not available: {problem}"));
            island.glass = false;
        }
        let startup = Startup::default();
        let tray = Tray::new(events, startup.is_enabled())
            .inspect_err(|e| log::write(&format!("the tray icon is not available: {e}")))
            .ok();
        let hotkeys = tray::register_hotkeys(events.clone())
            .inspect_err(|e| log::write(&format!("hotkeys are not available: {e}")))
            .ok();
        let canvas = gpu.canvas(ui.clone())?;
        let mut app = Self {
            gpu,
            screens,
            home: 0,
            tooltip: Tooltip::new(&ui),
            ui: Pane::new(ui, canvas),
            glass,
            scale,
            at: [Spring::new(0.0); 2],
            island,
            blobs: Vec::new(),
            font: Font::default(),
            tray,
            _hotkeys: hotkeys,
            startup,
            tip: None,
            pressed: None,
            drag: None,
            stroke: None,
            typing: None,
            summoned: None,
            raise_at: None,
            history: Vec::new(),
            shapes: Vec::new(),
            events: events.clone(),
        };
        app.dock(0);
        app.jump(app.at.map(|s| s.target));
        app.update_cursor(event_loop);
        app.show_windows(true);
        app.island.wake(); // show what is in it, once
        Ok(app)
    }

    // --- frames ---

    /// Whichever window the system asks to repaint, draw all that need it. Windows always asks for the
    /// topmost one first, so an animating toolbar would otherwise hold up the ink.
    fn draw(&mut self) {
        self.gpu.add_glyphs(&mut self.font.uploads);
        for screen in &mut self.screens {
            if !screen.present || !std::mem::take(&mut screen.pane.stale) {
                continue;
            }
            let dt = screen.pane.tick();
            let animating = screen.ink.step(dt);
            self.shapes.clear();
            screen.ink.emit(&mut self.shapes, screen.size[0]);
            let shown = self.gpu.draw(&mut screen.pane.canvas, &self.shapes, 0.0);
            screen.pane.finish(animating || !shown);
        }
        if std::mem::take(&mut self.ui.stale) {
            self.draw_ui();
        }
    }

    fn draw_ui(&mut self) {
        let dt = self.ui.tick();
        let mut animating = self.island.step(dt);
        let [x, y] = &mut self.at;
        if x.step(dt) | y.step(dt) {
            animating = true;
            self.place_windows();
        }
        self.shapes.clear();
        self.island.emit(&mut self.shapes, self.scale);
        // On the edge of the screen, nothing may show on a monitor above it.
        let top = if self.island.mode == Mode::Pill { TOP * self.scale } else { 0.0 };
        let shown = self.gpu.draw(&mut self.ui.canvas, &self.shapes, top);
        let blobs: Vec<Shape> = self.island.blobs().iter().map(|b| b.scaled(self.scale)).collect();
        if blobs != self.blobs {
            self.glass.shape(&blobs, top);
            self.blobs = blobs;
        }
        if self.island.is_gone() {
            self.show_windows(false);
            animating = false;
        }
        self.ui.finish(animating || (self.island.is_shown() && !shown));
    }

    fn redraw(&mut self) {
        for screen in &mut self.screens {
            screen.pane.redraw();
        }
        self.ui.redraw();
    }

    // --- where the island is ---

    fn place_windows(&self) {
        let at = platform::position(self.at.each_ref().map(|s| s.value), self.scale);
        self.glass.window.set_outer_position(at);
        self.ui.window.set_outer_position(at);
    }

    fn show_windows(&self, visible: bool) {
        platform::set_visible(&self.glass.window, visible);
        platform::set_visible(&self.ui.window, visible);
        // Another app that also stays on top may have covered the ink, for example by getting the keyboard.
        for screen in self.screens.iter().filter(|s| s.present) {
            platform::raise(&screen.pane.window);
        }
        if visible {
            platform::raise(&self.glass.window);
            platform::raise(&self.ui.window);
        }
    }

    /// Go there at once instead of gliding.
    fn jump(&mut self, at: Vec2) {
        for (spring, v) in self.at.iter_mut().zip(at) {
            spring.jump(v);
        }
        self.place_windows();
    }

    /// The middle of the disc on the desktop.
    fn center(&self) -> Vec2 {
        std::array::from_fn(|k| self.at[k].target + CENTER[k] * self.scale)
    }

    fn screen_at(&self, p: Vec2) -> usize {
        let there = (0..self.screens.len()).filter(|&i| self.screens[i].present);
        there
            .min_by(|&a, &b| self.screens[a].distance(p).total_cmp(&self.screens[b].distance(p)))
            .unwrap_or(0)
    }

    fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        for window in [&self.glass.window, &self.ui.window] {
            resize(window, ui_size(scale), scale);
        }
        self.blobs.clear();
        self.ui.redraw();
    }

    /// Become the pill at the top of a screen.
    fn dock(&mut self, home: usize) {
        self.home = home;
        let (origin, size) = (self.screens[home].origin, self.screens[home].size);
        self.set_scale(self.screens[home].scale);
        self.island.set_notch(platform::notch(&self.screens[home].monitor));
        self.island.set_mode(Mode::Pill);
        self.at[0].to(origin[0] + size[0] / 2.0 - CENTER[0] * self.scale);
        self.at[1].to(origin[1] - TOP * self.scale);
        self.ui.redraw();
    }

    /// Become the disc, with its middle there, as far as the screen allows.
    fn float(&mut self, center: Vec2) {
        self.home = self.screen_at(center);
        let screen = &self.screens[self.home];
        let edge = 40.0 * screen.scale;
        let center: Vec2 = std::array::from_fn(|k| {
            center[k].clamp(screen.origin[k] + edge, screen.origin[k] + screen.size[k] - edge)
        });
        self.set_scale(screen.scale);
        self.island.set_mode(Mode::Disc);
        for k in 0..2 {
            self.at[k].to(center[k] - CENTER[k] * self.scale);
        }
        self.face_inwards();
        self.ui.redraw();
    }

    /// Let the disc open its palette towards the middle of the screen, where there is room.
    fn face_inwards(&mut self) {
        let screen = &self.screens[self.home];
        let center = self.center();
        let [dx, dy]: Vec2 = std::array::from_fn(|k| screen.origin[k] + screen.size[k] / 2.0 - center[k]);
        let far = dx.hypot(dy) > 60.0 * self.scale;
        self.island.set_side(if far { dy.atan2(dx) } else { std::f32::consts::FRAC_PI_2 });
    }

    /// Cover every monitor there is now, and keep the island on one of them.
    fn refresh_screens(&mut self, event_loop: &ActiveEventLoop) {
        let monitors: Vec<MonitorHandle> = event_loop.available_monitors().collect();
        if monitors.is_empty() {
            return; // for a moment, while the display is being switched
        }
        for screen in &mut self.screens {
            let there = monitors.iter().any(|m| m.name() == screen.monitor.name());
            if there != screen.present {
                screen.present = there;
                platform::set_visible(&screen.pane.window, there);
            }
        }
        for monitor in monitors {
            if let Some(screen) = self.screens.iter_mut().find(|s| s.monitor.name() == monitor.name()) {
                screen.fit(monitor);
                continue;
            }
            let pane = cover(event_loop, &self.events, &monitor)
                .and_then(|window| Ok(Pane::new(window.clone(), self.gpu.canvas(window)?)));
            match pane {
                Ok(pane) => {
                    self.screens.push(Screen::new(pane, monitor));
                    let _ = self.apply_drawing(self.island.drawing);
                }
                Err(e) => log::write(&format!("could not cover a new screen: {e}")),
            }
        }
        if !self.screens[self.home].present {
            self.home = self.screen_at(self.center());
        }
        match self.island.mode {
            Mode::Pill => self.dock(self.home),
            Mode::Disc => self.float(self.center()),
        }
        self.show_windows(self.island.is_shown());
        self.update_cursor(event_loop);
        self.redraw();
    }

    // --- actions ---

    fn sync_tray(&self) {
        if let Some(tray) = &self.tray {
            tray.sync(self.island.is_shown(), self.island.drawing, self.startup.is_enabled());
        }
    }

    fn apply_drawing(&self, on: bool) -> Result<(), String> {
        for screen in &self.screens {
            platform::set_click_through(&screen.pane.window, !on)?;
        }
        Ok(())
    }

    fn set_drawing(&mut self, on: bool) -> Result<(), String> {
        self.end_text(true);
        self.stroke = None;
        for screen in &mut self.screens {
            screen.ink.cancel();
        }
        if on {
            self.show_toolbar(); // drawing needs the toolbar to get back out
        }
        let result = self.apply_drawing(on);
        match &result {
            Ok(()) => self.island.set_drawing(on),
            Err(e) => {
                log::write(&format!("could not switch mode: {e}"));
                let _ = self.apply_drawing(self.island.drawing);
            }
        }
        self.show_windows(self.island.is_shown());
        self.sync_tray();
        self.redraw();
        result
    }

    fn show_toolbar(&mut self) {
        if !self.island.is_shown() {
            self.island.set_shown(true);
            self.show_windows(true);
            self.sync_tray();
            self.ui.redraw();
        }
    }

    fn hide_toolbar(&mut self) {
        // Without the toolbar it would be hard to see how to leave draw mode, so leave it first.
        let _ = self.set_drawing(false);
        self.island.set_shown(false);
        self.set_tip(None);
        self.sync_tray();
        self.ui.redraw();
    }

    /// Change the ink, and remember which screens an undo has to go back to.
    fn change(&mut self, change: impl Fn(usize, &mut Ink)) {
        let mut changed = Vec::new();
        for (i, screen) in self.screens.iter_mut().enumerate() {
            let before = screen.ink.actions();
            change(i, &mut screen.ink);
            if screen.ink.actions() > before {
                changed.push(i);
            }
            screen.pane.redraw();
        }
        if !changed.is_empty() {
            self.history.push(changed);
        }
    }

    fn run(&mut self, command: Command) {
        match command {
            Command::Draw(on) => {
                let _ = self.set_drawing(on);
            }
            Command::Undo => {
                if let Some((i, _)) = &self.typing {
                    self.screens[*i].ink.undo();
                    self.end_text(true);
                } else {
                    for i in self.history.pop().unwrap_or_default() {
                        self.screens[i].ink.undo();
                    }
                }
                self.redraw();
            }
            Command::Clear => {
                self.end_text(true);
                self.change(|_, ink| ink.clear());
            }
        }
    }

    fn click(&mut self, item: Item, event_loop: &ActiveEventLoop) {
        self.end_text(true);
        if let Some(command) = self.island.click(item) {
            self.run(command);
        }
        self.update_cursor(event_loop);
        self.ui.redraw();
    }

    fn outside_event(&mut self, event: Event, event_loop: &ActiveEventLoop) {
        match event {
            Event::ShowToolbar => {
                self.show_toolbar();
                self.island.wake();
                self.ui.redraw();
            }
            Event::ToggleToolbar if self.island.is_shown() => self.hide_toolbar(),
            Event::ToggleToolbar => self.outside_event(Event::ShowToolbar, event_loop),
            Event::ToggleDrawing | Event::Wake => {
                let on = !self.island.drawing;
                if on && self.island.mode == Mode::Pill {
                    // Come to the screen that is being used.
                    let there = platform::cursor_position().map(|p| self.screen_at(p));
                    if let Some(there) = there.filter(|&i| i != self.home) {
                        self.dock(there);
                        self.jump(self.at.map(|s| s.target));
                    }
                }
                if self.set_drawing(on).is_ok() && on {
                    self.island.wake();
                } else {
                    self.island.draw_started();
                }
                self.update_cursor(event_loop);
            }
            Event::Summon(pressed) => self.summon(pressed, event_loop),
            Event::ToggleStartup => {
                if let Err(e) = self.startup.set(!self.startup.is_enabled()) {
                    log::write(&format!("could not change the startup entry: {e}"));
                }
                self.sync_tray();
            }
            Event::Undo => self.run(Command::Undo),
            Event::Clear => self.run(Command::Clear),
            Event::ScreenChanged => self.refresh_screens(event_loop),
            Event::PointerMoved => {
                // macOS has no windows with holes in them, so decide by where the mouse is.
                let Some(p) = platform::cursor_position() else { return };
                let p = self.local(p);
                let over = self.island.is_shown() && self.island.contains(p);
                if self.pressed.is_none() && self.drag.is_none() {
                    let _ = platform::set_click_through(&self.ui.window, !over);
                    if over {
                        self.ui.cursor = p.map(|v| v * self.scale);
                        self.ui_moved();
                        self.ui.redraw();
                    } else {
                        self.pointer_left();
                    }
                }
            }
            Event::Quit => event_loop.exit(),
        }
    }

    /// Tapping the hotkey brings the disc to the mouse, and tapping it again sends it back up. While it is
    /// held, the disc is there until the key is released, and picks what the mouse is on.
    fn summon(&mut self, pressed: bool, event_loop: &ActiveEventLoop) {
        if pressed {
            if self.island.mode == Mode::Disc && self.island.is_shown() {
                self.summoned = None;
                self.dock(self.screen_at(self.center()));
                return;
            }
            let Some(mouse) = platform::cursor_position() else { return };
            self.show_toolbar();
            self.float(mouse);
            self.jump(self.at.map(|s| s.target));
            self.island.wake();
            self.summoned = Some(Instant::now());
        } else if self.summoned.take().is_some_and(|since| since.elapsed() > HOLD) {
            let item = platform::cursor_position().and_then(|p| self.island.hit(self.local(p)));
            if let Some(item @ Item::Primary(_)) = item {
                self.click(item, event_loop);
            }
            self.dock(self.home);
        }
        self.ui.redraw();
    }

    // --- text ---

    fn start_text(&mut self, i: usize) {
        let brush = self.brush(i);
        let screen = &mut self.screens[i];
        screen.ink.begin(brush, screen.pane.cursor);
        self.typing = Some((i, platform::focus(&screen.pane.window)));
        self.show_windows(true); // getting the keyboard put the overlay on top of them
    }

    /// Keep what was typed. `give_back` returns the keyboard to the app that had it.
    fn end_text(&mut self, give_back: bool) {
        let Some((i, focus)) = self.typing.take() else { return };
        self.change(|k, ink| {
            if k == i {
                ink.finish();
            }
        });
        if give_back {
            focus.give_back(&self.screens[i].pane.window);
            // If that app stays on top too, it comes to the front as soon as it notices.
            self.raise_at = Some(Instant::now() + Duration::from_millis(100));
        }
    }

    fn step_raise(&mut self) -> Option<Instant> {
        if self.raise_at.is_some_and(|at| Instant::now() >= at) {
            self.raise_at = None;
            self.show_windows(self.island.is_shown());
        }
        self.raise_at
    }

    fn typed(&mut self, i: usize, event: KeyEvent) {
        if event.state != ElementState::Pressed || !self.typing.as_ref().is_some_and(|t| t.0 == i) {
            return;
        }
        let (ink, font) = (&mut self.screens[i].ink, &mut self.font);
        match event.logical_key {
            Key::Named(NamedKey::Escape) => self.end_text(true),
            Key::Named(NamedKey::Enter) => ink.edit(font, |t| t.push('\n')),
            Key::Named(NamedKey::Backspace) => ink.edit(font, |t| {
                t.pop();
            }),
            _ => {
                let letters: String =
                    event.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()).collect();
                ink.edit(font, |t| t.push_str(&letters));
            }
        }
        self.screens[i].pane.redraw();
    }

    // --- drawing ---

    fn brush(&self, screen: usize) -> Brush {
        let scale = self.screens[screen].scale;
        Brush {
            tool: self.island.tool(),
            color: self.island.color(),
            width: self.island.width() * scale,
            scale,
            fades: self.island.fades(),
        }
    }

    /// Show a ring the size of the brush, or a crosshair for shapes.
    fn update_cursor(&self, event_loop: &ActiveEventLoop) {
        for (i, screen) in self.screens.iter().enumerate() {
            let brush = self.brush(i);
            let [r, g, b, _] = brush.color;
            let color = [r, g, b, 1.0];
            let (diameter, color) = match brush.tool {
                Tool::Eraser | Tool::PixelEraser => (ERASER_RADIUS * 2.0 * brush.scale, white(1.0)),
                Tool::Highlighter => (brush.width * HIGHLIGHTER_SCALE, color),
                Tool::Pen => (brush.width, color),
                Tool::Laser => (8.0 * brush.scale, color),
                Tool::Text => {
                    screen.pane.window.set_cursor(CursorIcon::Text);
                    continue;
                }
                _ => {
                    screen.pane.window.set_cursor(CursorIcon::Crosshair);
                    continue;
                }
            };
            let (pixels, size) = icons::ring_cursor(diameter, color, brush.scale);
            let size = size as u16;
            match CustomCursor::from_rgba(pixels, size, size, size / 2, size / 2) {
                Ok(source) => screen.pane.window.set_cursor(event_loop.create_custom_cursor(source)),
                Err(e) => log::write(&format!("could not make the brush cursor: {e}")),
            }
        }
    }

    fn overlay_event(&mut self, i: usize, event: WindowEvent, event_loop: &ActiveEventLoop) {
        match event {
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Resized(size) => {
                self.gpu.resize(&mut self.screens[i].pane.canvas, size.width, size.height);
                self.screens[i].pane.redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.refresh_screens(event_loop),
            WindowEvent::KeyboardInput { event, .. } => return self.typed(i, event),
            WindowEvent::Focused(false) if self.typing.as_ref().is_some_and(|t| t.0 == i) => {
                return self.end_text(false);
            }
            _ => {}
        }
        for pointer in self.screens[i].pane.pointer(&event) {
            let brush = self.brush(i);
            match pointer {
                Pointer::Move(position) => {
                    self.screens[i].pane.cursor = position;
                    if self.stroke == Some(i) {
                        self.change(|k, ink| {
                            if k == i {
                                ink.extend(brush, position);
                            }
                        });
                    }
                }
                Pointer::Down if self.island.drawing => {
                    self.island.draw_started();
                    self.ui.redraw();
                    if self.typing.is_some() {
                        self.end_text(true);
                    } else if brush.tool == Tool::Text {
                        self.start_text(i);
                    } else {
                        self.stroke = Some(i);
                        let at = self.screens[i].pane.cursor;
                        self.change(|k, ink| {
                            if k == i {
                                ink.begin(brush, at);
                            }
                        });
                    }
                    self.screens[i].pane.redraw();
                }
                Pointer::Up if self.stroke == Some(i) => {
                    self.stroke = None;
                    self.change(|k, ink| {
                        if k == i {
                            ink.finish();
                        }
                    });
                }
                Pointer::Second if self.island.drawing => self.run(Command::Undo),
                _ => {}
            }
        }
    }

    // --- using the island ---

    /// From a place on the desktop to one in the island.
    fn local(&self, p: Vec2) -> Vec2 {
        std::array::from_fn(|k| (p[k] - self.at[k].value) / self.scale)
    }

    fn set_tip(&mut self, item: Option<Item>) {
        if self.tip.map(|t| t.0) == item {
            return;
        }
        self.tooltip.hide();
        self.tip = item.zip(Tooltip::DELAY).map(|(item, delay)| (item, Instant::now() + delay, false));
    }

    /// Show the tooltip if it is time to. Returns when to ask again.
    fn step_tip(&mut self) -> Option<Instant> {
        let (item, due, shown) = self.tip.as_mut()?;
        if *shown {
            return None;
        }
        if Instant::now() < *due {
            return Some(*due);
        }
        *shown = true;
        // Below everything, so that it never covers something that can be clicked.
        let bottom = self.blobs.iter().flat_map(|b| b.polygon(0.0)).map(|p| p[1]).fold(0.0, f32::max);
        let x = self.at[0].value + (self.island.place(*item)?[0] - 20.0) * self.scale;
        let y = self.at[1].value + bottom + 8.0 * self.scale;
        self.tooltip.show(self.island.tooltip(*item), [x as i32, y as i32]);
        None
    }

    fn pointer_left(&mut self) {
        if self.drag.as_ref().is_none_or(|d| !d.moving) {
            self.island.pointer(None);
            self.set_tip(None);
            self.ui.redraw();
        }
    }

    fn ui_event(&mut self, event: WindowEvent, event_loop: &ActiveEventLoop) {
        match event {
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Resized(size) => {
                self.gpu.resize(&mut self.ui.canvas, size.width, size.height);
                // On a screen with another scale, Windows resizes the window too, on top of what we did.
                self.set_scale(self.scale);
            }
            _ => {}
        }
        for pointer in self.ui.pointer(&event) {
            match pointer {
                Pointer::Move(position) => {
                    self.ui.cursor = position;
                    self.ui_moved();
                }
                Pointer::Leave => self.pointer_left(),
                Pointer::Down => {
                    self.set_tip(None);
                    self.face_inwards();
                    let p = self.ui.cursor;
                    self.pressed = self.island.hit(p.map(|v| v / self.scale));
                    self.island.press(self.pressed);
                    match self.pressed.filter(|&i| Island::is_slider(i)) {
                        Some(slider) => self.island.slide(slider, p.map(|v| v / self.scale)),
                        None => {
                            let start = std::array::from_fn(|k| self.at[k].value + p[k]);
                            self.drag = Some(Drag { start, grab: p, moving: false });
                        }
                    }
                }
                Pointer::Up => {
                    self.island.press(None);
                    if self.drag.take().is_some_and(|d| d.moving) {
                        self.pressed = None;
                        self.drop_island();
                    }
                    // Like any button: only counts if released where it was pressed.
                    let released = self.island.hit(self.ui.cursor.map(|v| v / self.scale));
                    if let Some(item) = self.pressed.take().filter(|&i| Some(i) == released) {
                        self.click(item, event_loop);
                    }
                    self.update_cursor(event_loop);
                }
                Pointer::Second => {
                    self.set_tip(None);
                    if let Some(tray) = &self.tray {
                        tray.show_menu();
                    }
                }
            }
            self.ui.redraw();
        }
    }

    fn ui_moved(&mut self) {
        let p = self.ui.cursor.map(|v| v / self.scale);
        self.island.pointer(Some(p));
        if let Some(slider) = self.pressed.filter(|&i| Island::is_slider(i)) {
            return self.island.slide(slider, p);
        }
        if self.drag.is_some() {
            // Not the position in the event: that is relative to where the window was at the time.
            let mouse = platform::cursor_position()
                .unwrap_or_else(|| std::array::from_fn(|k| self.at[k].value + self.ui.cursor[k]));
            return self.drag_to(mouse);
        }
        let item = self.island.hit(p);
        self.set_tip(item);
        self.ui.window.set_cursor(if item.is_some() { CursorIcon::Pointer } else { CursorIcon::Grab });
    }

    fn drag_to(&mut self, mouse: Vec2) {
        let there = self.screen_at(mouse);
        let Some(drag) = &mut self.drag else { return };
        let pulled = (mouse[0] - drag.start[0]).hypot(mouse[1] - drag.start[1]) / self.scale;
        let needed = if self.island.mode == Mode::Pill { DETACH } else { 6.0 };
        if !drag.moving && pulled < needed {
            return;
        }
        drag.moving = true;
        let scale = self.screens[there].scale;
        drag.grab = drag.grab.map(|v| v * scale / self.scale);
        if scale != self.scale {
            self.set_scale(scale);
        }
        let Some(drag) = &mut self.drag else { return };
        // The disc is smaller than the pill was, so let it slide under the mouse.
        for k in 0..2 {
            let (middle, reach) = (CENTER[k] * self.scale, 30.0 * self.scale);
            let inside = drag.grab[k].clamp(middle - reach, middle + reach);
            drag.grab[k] += (inside - drag.grab[k]) * 0.3;
        }
        let at = std::array::from_fn(|k| mouse[k] - drag.grab[k]);
        self.pressed = None;
        self.island.press(None);
        self.island.set_mode(Mode::Disc);
        self.set_tip(None);
        self.jump(at);
    }

    fn drop_island(&mut self) {
        let center = self.center();
        let i = self.screen_at(center);
        let screen = &self.screens[i];
        let below = center[1] - screen.origin[1];
        let beside = (center[0] - screen.origin[0] - screen.size[0] / 2.0).abs();
        if below < DOCK * screen.scale && beside < CENTER[0] * screen.scale {
            self.dock(i);
        } else {
            self.float(center);
        }
    }

    /// Switch modes for real; `set_click_through` fails unless the system confirms each change.
    fn self_test(&mut self) -> Result<(), String> {
        for on in [true, false] {
            self.set_drawing(on)?;
        }
        self.redraw();
        self.draw();
        self.tooltip.show("A tooltip", [0, 0]);
        if !self.tooltip.is_shown() {
            return Err("no tooltip".into());
        }
        if self.font.glyph('A', 30).advance == 0.0 {
            return Err("no font for the text tool".into());
        }
        if self.tray.is_none() { Err("no tray icon".into()) } else { Ok(()) }
    }
}

struct Runner {
    app: Option<App>,
    events: EventLoopProxy<Event>,
    started: Instant,
    deadline: Option<Instant>,
    self_test: bool,
    result: Result<(), String>,
}

impl ApplicationHandler<Event> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_some() {
            return;
        }
        match App::new(event_loop, &self.events) {
            Ok(mut app) => {
                let (ms, screens) = (self.started.elapsed().as_millis(), app.screens.len());
                log::write(&format!("ready in {ms} ms on {}, screens: {screens}", app.gpu.describe()));
                if self.self_test {
                    self.result = app.self_test();
                    event_loop.exit();
                }
                self.app = Some(app);
            }
            Err(e) => {
                self.result = Err(e);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        if let Some(app) = &mut self.app {
            app.outside_event(event, event_loop);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(app) = &mut self.app else { return };
        if event == WindowEvent::CloseRequested {
            event_loop.exit();
        } else if id == app.ui.window.id() {
            app.ui_event(event, event_loop);
        } else if let Some(i) = app.screens.iter().position(|s| s.pane.window.id() == id) {
            app.overlay_event(i, event, event_loop);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            event_loop.exit();
        }
        let timers = self.app.as_mut().map(|app| [app.step_tip(), app.step_raise()]);
        let timers = timers.into_iter().flatten().flatten();
        event_loop.set_control_flow(match timers.chain(self.deadline).min() {
            Some(next) => ControlFlow::WaitUntil(next),
            None => ControlFlow::Wait,
        });
    }
}

fn run() -> Result<(), String> {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut deadline, mut self_test) = (None, false);
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["--version"] => {
            println!("Screen Draw {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        ["--self-test"] => self_test = true,
        // For automated runs, so that they can't leave the overlay behind.
        ["--exit-after", seconds] => {
            let seconds = seconds.parse().map_err(|_| "--exit-after needs whole seconds")?;
            deadline = Some(started + Duration::from_secs(seconds));
        }
        _ => return Err(USAGE.into()),
    }

    let name = if self_test { "ScreenDraw-self-test" } else { "ScreenDraw" };
    let Some(instance) = Instance::claim(name) else {
        return Ok(()); // the running copy has been asked to show its toolbar
    };
    let mut builder = EventLoop::with_user_event();
    platform::configure(&mut builder);
    let event_loop = builder.build().map_err(|e| e.to_string())?;
    let events = event_loop.create_proxy();
    let show = events.clone();
    instance.on_show(move || {
        let _ = show.send_event(Event::ShowToolbar);
    });
    let mut runner = Runner { app: None, events, started, deadline, self_test, result: Ok(()) };
    event_loop.run_app(&mut runner).map_err(|e| e.to_string())?;
    runner.result
}

fn main() -> std::process::ExitCode {
    std::panic::set_hook(Box::new(|info| log::write(&format!("crashed: {info}"))));
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            log::write(&format!("stopped: {e}"));
            std::process::ExitCode::FAILURE
        }
    }
}
