//! Screen Draw: draw on top of anything on your screen, then click straight through it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod gpu;
mod icons;
mod ink;
mod log;
mod platform;
mod shape;
mod toolbar;
mod tray;

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::window::{CursorIcon, CustomCursor, Window, WindowId, WindowLevel};

use anim::Spring;
use gpu::{Canvas, Gpu};
use ink::{Brush, ERASER_RADIUS, HIGHLIGHTER_SCALE, Ink, Tool};
use platform::{Instance, Startup, Tooltip};
use shape::{Shape, white};
use toolbar::{Item, Toolbar};
use tray::Tray;

const USAGE: &str = "usage: ScreenDraw [--version | --self-test | --exit-after <seconds>]";
/// Logical pixels between the toolbar and the edge of the screen.
const MARGIN: f64 = 12.0;
/// Height kept free for the taskbar or menu bar when fitting the toolbar, in logical pixels.
const RESERVED: f64 = 64.0;

/// Things that reach the app from outside its two windows.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    ShowToolbar,
    ToggleToolbar,
    ToggleDrawing,
    ToggleStartup,
    Clear,
    ScreenChanged,
    Quit,
}

/// The mouse, a finger or a pen; they all do the same.
enum Pointer {
    Move(PhysicalPosition<f64>),
    Down,
    Up,
    Leave,
}

struct Pane {
    window: Arc<Window>,
    canvas: Canvas,
    last_frame: Option<Instant>,
    /// Something changed since the last frame.
    stale: bool,
    cursor: PhysicalPosition<f64>,
    finger: Option<u64>,
}

impl Pane {
    fn new(window: Arc<Window>, canvas: Canvas) -> Self {
        window.request_redraw();
        Self {
            window,
            canvas,
            last_frame: None,
            stale: true,
            cursor: PhysicalPosition::default(),
            finger: None,
        }
    }

    fn redraw(&mut self) {
        self.stale = true;
        self.window.request_redraw();
    }

    /// Seconds to advance animations by. The first frame after a pause must not jump.
    fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |t| (now - t).as_secs_f32().min(0.05));
        self.last_frame = Some(now);
        dt
    }

    fn finish(&mut self, animating: bool) {
        if animating {
            self.redraw();
        } else {
            self.last_frame = None;
        }
    }

    /// What a window event means for the pointer. Only the first finger counts.
    fn pointer(&mut self, event: &WindowEvent) -> Vec<Pointer> {
        match *event {
            WindowEvent::CursorMoved { position, .. } => vec![Pointer::Move(position)],
            WindowEvent::CursorLeft { .. } => vec![Pointer::Leave],
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                vec![if state == ElementState::Pressed { Pointer::Down } else { Pointer::Up }]
            }
            WindowEvent::Touch(touch) if self.finger.is_none_or(|id| id == touch.id) => {
                let at = Pointer::Move(touch.location);
                match touch.phase {
                    TouchPhase::Started => {
                        self.finger = Some(touch.id);
                        vec![at, Pointer::Down]
                    }
                    TouchPhase::Moved => vec![at],
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        self.finger = None;
                        vec![at, Pointer::Up, Pointer::Leave]
                    }
                }
            }
            _ => Vec::new(),
        }
    }
}

fn primary_monitor(event_loop: &ActiveEventLoop) -> Option<MonitorHandle> {
    event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next())
}

/// Physical pixels per toolbar pixel: the display scale, or less if the toolbar wouldn't fit.
fn fit(screen: PhysicalSize<u32>, scale: f64, height: f32) -> f32 {
    let room = screen.height as f64 - RESERVED * scale;
    scale.min(room / height as f64) as f32
}

struct App {
    gpu: Gpu,
    overlay: Pane,
    bar_pane: Pane,
    ink: Ink,
    bar: Toolbar,
    tray: Option<Tray>,
    startup: Startup,
    tooltip: Tooltip,
    tip: Option<(Item, Instant, bool)>,
    /// Display scale, for the ink.
    scale: f32,
    /// Size of the toolbar, see `fit`.
    bar_scale: f32,
    bar_visible: bool,
    slide: Spring,
    bar_pos: PhysicalPosition<f64>,
    pressed: Option<Item>,
    dragging_from: Option<PhysicalPosition<f64>>,
    down: bool,
    shapes: Vec<Shape>,
}

impl App {
    fn new(event_loop: &ActiveEventLoop, events: &EventLoopProxy<Event>) -> Result<Self, String> {
        let monitor = primary_monitor(event_loop).ok_or("no screen found")?;
        let (origin, size, scale) = (monitor.position(), monitor.size(), monitor.scale_factor());
        let bar = Toolbar::new();
        let bar_scale = fit(size, scale, bar.height);

        let base = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        let create = |attributes, owner| {
            let window = event_loop.create_window(platform::attributes(attributes, owner));
            window.map(Arc::new).map_err(|e| e.to_string())
        };
        let attributes = base.clone().with_title("Screen Draw overlay").with_position(origin);
        let overlay = create(attributes.with_inner_size(size), None)?;
        platform::prepare_overlay(&overlay, events.clone())?;

        let bar_size = Self::bar_size(&bar, bar_scale);
        let y = origin.y as f64 + (size.height as f64 - bar_size.height as f64) / 2.0;
        let bar_pos = PhysicalPosition::new(origin.x as f64 - bar_size.width as f64, y);
        let attributes = base.with_title("Screen Draw toolbar").with_position(bar_pos);
        let window = create(attributes.with_inner_size(bar_size), Some(&overlay))?;
        if let Err(e) = platform::prepare_toolbar(&window) {
            log::write(&format!("the glass effect is not available: {e}"));
        }

        let (gpu, overlay_canvas) = Gpu::new(overlay.clone())?;
        let bar_canvas = gpu.canvas(window.clone())?;
        let mut slide = Spring::new(bar_pos.x as f32, 150.0, 0.28);
        slide.to((origin.x as f64 + MARGIN * scale) as f32);
        let startup = Startup::default();
        let tray = Tray::new(events, startup.is_enabled())
            .inspect_err(|e| log::write(&format!("the tray icon is not available: {e}")))
            .ok();
        let app = Self {
            gpu,
            tooltip: Tooltip::new(&window),
            overlay: Pane::new(overlay, overlay_canvas),
            bar_pane: Pane::new(window, bar_canvas),
            ink: Ink::default(),
            bar,
            tray,
            startup,
            tip: None,
            scale: scale as f32,
            bar_scale,
            bar_visible: true,
            slide,
            bar_pos,
            pressed: None,
            dragging_from: None,
            down: false,
            shapes: Vec::new(),
        };
        app.update_cursor(event_loop);
        Ok(app)
    }

    fn bar_size(bar: &Toolbar, scale: f32) -> PhysicalSize<u32> {
        PhysicalSize::new((toolbar::WIDTH * scale).round() as u32, (bar.height * scale).round() as u32)
    }

    fn brush(&self) -> Brush {
        Brush {
            tool: self.bar.tool,
            color: toolbar::COLORS[self.bar.color],
            width: toolbar::WIDTHS[self.bar.size] * self.scale,
            scale: self.scale,
        }
    }

    // --- frames ---

    /// Whichever window the system asks to repaint, draw both if they need it. Windows always asks
    /// for the topmost one first, so an animating toolbar would otherwise hold up the ink.
    fn draw(&mut self) {
        if std::mem::take(&mut self.overlay.stale) {
            self.draw_overlay();
        }
        if std::mem::take(&mut self.bar_pane.stale) {
            self.draw_bar();
        }
    }

    fn draw_overlay(&mut self) {
        let dt = self.overlay.tick();
        let animating = self.ink.step(dt);
        self.shapes.clear();
        self.ink.emit(&mut self.shapes, self.overlay.window.inner_size().width as f32);
        let shown = self.gpu.draw(&mut self.overlay.canvas, &self.shapes);
        self.overlay.finish(animating || !shown);
    }

    fn draw_bar(&mut self) {
        let dt = self.bar_pane.tick();
        let mut animating = self.bar.step(dt);
        if self.slide.step(dt) {
            self.bar_pos.x = self.slide.value as f64;
            self.bar_pane.window.set_outer_position(self.bar_pos);
            animating = true;
        }
        self.shapes.clear();
        self.bar.emit(&mut self.shapes, self.bar_scale);
        let shown = self.gpu.draw(&mut self.bar_pane.canvas, &self.shapes);
        if !self.bar_visible && self.bar.is_packed() {
            platform::set_visible(&self.bar_pane.window, false);
            animating = false;
        }
        self.bar_pane.finish(animating || (self.bar_visible && !shown));
    }

    // --- actions ---

    fn sync_tray(&self) {
        if let Some(tray) = &self.tray {
            tray.sync(self.bar_visible, self.bar.drawing, self.startup.is_enabled());
        }
    }

    fn set_drawing(&mut self, on: bool, event_loop: &ActiveEventLoop) -> Result<(), String> {
        self.ink.cancel();
        self.down = false;
        if on {
            self.fit_to_screen(event_loop);
            self.show_toolbar(event_loop); // drawing needs the toolbar to get back out
        }
        let result = platform::set_click_through(&self.overlay.window, !on);
        match &result {
            Ok(()) => self.bar.set_drawing(on),
            Err(e) => log::write(&format!("could not switch mode: {e}")),
        }
        self.sync_tray();
        self.redraw();
        result
    }

    fn show_toolbar(&mut self, event_loop: &ActiveEventLoop) {
        if self.bar_visible {
            return;
        }
        self.bar_visible = true;
        self.fit_to_screen(event_loop);
        self.bar.set_open(true);
        platform::set_visible(&self.bar_pane.window, true);
        self.sync_tray();
        self.redraw();
    }

    fn hide_toolbar(&mut self, event_loop: &ActiveEventLoop) {
        // Without the toolbar it would be hard to see how to leave draw mode, so leave it first.
        let _ = self.set_drawing(false, event_loop);
        self.bar_visible = false;
        self.bar.set_open(false);
        self.set_tip(None);
        self.sync_tray();
        self.redraw();
    }

    fn redraw(&mut self) {
        self.overlay.redraw();
        self.bar_pane.redraw();
    }

    /// Cover the primary screen, and keep the toolbar on it and small enough for it.
    fn fit_to_screen(&mut self, event_loop: &ActiveEventLoop) {
        let Some(monitor) = primary_monitor(event_loop) else { return };
        let (origin, size) = (monitor.position(), monitor.size());
        let window = &self.overlay.window;
        if window.outer_position().ok() != Some(origin) || window.inner_size() != size {
            window.set_outer_position(origin);
            let _ = window.request_inner_size(size);
        }
        let scale = monitor.scale_factor();
        self.scale = scale as f32;
        self.bar_scale = fit(size, scale, self.bar.height);
        let bar = Self::bar_size(&self.bar, self.bar_scale);
        if self.bar_pane.window.inner_size() != bar {
            let _ = self.bar_pane.window.request_inner_size(bar);
        }
        let target = PhysicalPosition::new(self.slide.target as f64, self.bar_pos.y);
        let x = target.x - origin.x as f64;
        let y = target.y - origin.y as f64;
        let on_screen = x + bar.width as f64 > 0.0
            && x < size.width as f64
            && y + bar.height as f64 > 0.0
            && y < size.height as f64;
        if !on_screen {
            self.bar_pos.y = origin.y as f64 + (size.height as f64 - bar.height as f64) / 2.0;
            self.slide = Spring::new((origin.x as f64 + MARGIN * scale) as f32, 150.0, 0.28);
            self.bar_pos.x = self.slide.value as f64;
            self.bar_pane.window.set_outer_position(self.bar_pos);
        }
        self.redraw();
    }

    /// Show a ring the size of the brush, or a crosshair for shapes.
    fn update_cursor(&self, event_loop: &ActiveEventLoop) {
        let brush = self.brush();
        let (diameter, color) = match brush.tool {
            Tool::Eraser => (ERASER_RADIUS * 2.0 * self.scale, white(1.0)),
            Tool::Highlighter => (brush.width * HIGHLIGHTER_SCALE, brush.color),
            tool if tool.is_freehand() => (brush.width, brush.color),
            _ => return self.overlay.window.set_cursor(CursorIcon::Crosshair),
        };
        let (pixels, size) = icons::ring_cursor(diameter, color, self.scale);
        let size = size as u16;
        match CustomCursor::from_rgba(pixels, size, size, size / 2, size / 2) {
            Ok(source) => self.overlay.window.set_cursor(event_loop.create_custom_cursor(source)),
            Err(e) => log::write(&format!("could not make the brush cursor: {e}")),
        }
    }

    fn activate(&mut self, item: Item, event_loop: &ActiveEventLoop) {
        match item {
            Item::Toggle => {
                let _ = self.set_drawing(!self.bar.drawing, event_loop);
            }
            Item::Tool(tool) => {
                self.bar.pick_tool(tool);
                if !self.bar.drawing {
                    let _ = self.set_drawing(true, event_loop); // picking a tool means you want to draw
                }
            }
            Item::Color(i) => self.bar.pick_color(i),
            Item::Size(i) => self.bar.pick_size(i),
            Item::Undo => self.ink.undo(),
            Item::Clear => self.ink.clear(),
            Item::Hide => self.hide_toolbar(event_loop),
            Item::Quit => event_loop.exit(),
        }
        self.update_cursor(event_loop);
        self.redraw();
    }

    fn outside_event(&mut self, event: Event, event_loop: &ActiveEventLoop) {
        match event {
            Event::ShowToolbar => self.show_toolbar(event_loop),
            Event::ToggleToolbar if self.bar_visible => self.hide_toolbar(event_loop),
            Event::ToggleToolbar => self.show_toolbar(event_loop),
            Event::ToggleDrawing => {
                let _ = self.set_drawing(!self.bar.drawing, event_loop);
            }
            Event::ToggleStartup => {
                if let Err(e) = self.startup.set(!self.startup.is_enabled()) {
                    log::write(&format!("could not change the startup entry: {e}"));
                }
                self.sync_tray();
            }
            Event::Clear => self.activate(Item::Clear, event_loop),
            Event::ScreenChanged => {
                self.fit_to_screen(event_loop);
                self.update_cursor(event_loop);
            }
            Event::Quit => event_loop.exit(),
        }
    }

    // --- tooltips ---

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
        let k = self.bar_scale as f64;
        let x = self.bar_pos.x + (toolbar::WIDTH as f64 + 6.0) * k;
        let y = self.bar_pos.y + (self.bar.y_of(*item) as f64 - 10.0) * k;
        self.tooltip.show(item.tooltip(self.bar.drawing), [x as i32, y as i32]);
        None
    }

    // --- input ---

    fn overlay_event(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Resized(size) => {
                self.gpu.resize(&mut self.overlay.canvas, size.width, size.height);
                self.overlay.redraw();
            }
            _ => {}
        }
        for pointer in self.overlay.pointer(&event) {
            let brush = self.brush();
            match pointer {
                Pointer::Move(position) => {
                    self.overlay.cursor = position;
                    if !self.down {
                        continue;
                    }
                    self.ink.extend(brush, [position.x as f32, position.y as f32]);
                }
                Pointer::Down if self.bar.drawing => {
                    self.down = true;
                    let PhysicalPosition { x, y } = self.overlay.cursor;
                    self.ink.begin(brush, [x as f32, y as f32]);
                }
                Pointer::Up if self.down => {
                    self.down = false;
                    self.ink.finish();
                }
                _ => continue,
            }
            self.overlay.redraw();
        }
    }

    fn bar_event(&mut self, event: WindowEvent, event_loop: &ActiveEventLoop) {
        match event {
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Resized(size) => {
                self.gpu.resize(&mut self.bar_pane.canvas, size.width, size.height);
                self.bar_pane.redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.fit_to_screen(event_loop),
            _ => {}
        }
        for pointer in self.bar_pane.pointer(&event) {
            match pointer {
                Pointer::Move(position) => self.bar_moved(position),
                Pointer::Leave => {
                    self.bar.pointer(None);
                    self.set_tip(None);
                }
                Pointer::Down => {
                    self.set_tip(None);
                    self.pressed = self.bar_item();
                    self.bar.press(self.pressed);
                    if self.pressed.is_none() {
                        self.dragging_from = Some(self.bar_pane.cursor);
                        self.slide = Spring::new(self.bar_pos.x as f32, 150.0, 0.28);
                    }
                }
                Pointer::Up => {
                    if self.dragging_from.take().is_some() {
                        self.slide = Spring::new(self.bar_pos.x as f32, 150.0, 0.28);
                    }
                    self.bar.press(None);
                    // Like any button: only counts if released where it was pressed.
                    let released = self.bar_item();
                    if let Some(item) = self.pressed.take().filter(|&i| Some(i) == released) {
                        self.activate(item, event_loop);
                    }
                }
            }
            self.bar_pane.redraw();
        }
    }

    fn bar_point(&self) -> [f32; 2] {
        let PhysicalPosition { x, y } = self.bar_pane.cursor;
        [x as f32 / self.bar_scale, y as f32 / self.bar_scale]
    }

    fn bar_item(&self) -> Option<Item> {
        self.bar.hit(self.bar_point())
    }

    fn bar_moved(&mut self, position: PhysicalPosition<f64>) {
        self.bar_pane.cursor = position;
        if let Some(grab) = self.dragging_from {
            self.bar_pos.x += position.x - grab.x;
            self.bar_pos.y += position.y - grab.y;
            self.bar_pane.window.set_outer_position(self.bar_pos);
            return;
        }
        self.bar.pointer(Some(self.bar_point()));
        let item = self.bar_item();
        self.set_tip(item);
        let cursor = if item.is_some() { CursorIcon::Pointer } else { CursorIcon::Move };
        self.bar_pane.window.set_cursor(cursor);
    }

    /// Switch modes for real; `set_click_through` fails unless the system confirms each change.
    fn self_test(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        for on in [true, false] {
            self.set_drawing(on, event_loop)?;
        }
        self.redraw();
        self.draw();
        self.tooltip.show(Item::Undo.tooltip(false), [0, 0]);
        if !self.tooltip.is_shown() {
            return Err("no tooltip".into());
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
                let ms = self.started.elapsed().as_millis();
                log::write(&format!("ready in {ms} ms on {}", app.gpu.describe()));
                if self.self_test {
                    self.result = app.self_test(event_loop);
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
        } else if id == app.overlay.window.id() {
            app.overlay_event(event);
        } else if id == app.bar_pane.window.id() {
            app.bar_event(event, event_loop);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            event_loop.exit();
        }
        let tip = self.app.as_mut().and_then(App::step_tip);
        event_loop.set_control_flow(match self.deadline.into_iter().chain(tip).min() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toolbar_shrinks_only_when_the_screen_is_too_small() {
        let height = Toolbar::new().height;
        assert_eq!(fit(PhysicalSize::new(2560, 1440), 1.0, height), 1.0);
        assert_eq!(fit(PhysicalSize::new(3840, 2160), 2.0, height), 2.0);
        for (w, h, scale) in [(1920, 1080, 1.5), (1366, 768, 1.0)] {
            let k = fit(PhysicalSize::new(w, h), scale, height);
            assert!(k < scale as f32 && k > 0.6 * scale as f32);
            assert!(height * k <= h as f32 - 60.0 * scale as f32);
        }
    }
}
