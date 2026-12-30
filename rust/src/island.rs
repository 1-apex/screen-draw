//! The floating controls: a pill at the top of the screen that opens under the mouse, or a round disc
//! anywhere else. Layout, hit testing and animation; knows nothing about windows or the GPU.
//!
//! Everything is in logical pixels within a window of a fixed size. The pill hangs from `TOP`, and the
//! disc is centered on `CENTER`, so changing one into the other hardly moves anything.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::anim::Spring;
use crate::art::Art;
use crate::ink::Tool;
use crate::shape::{Color, Shape, Vec2, rgb, white};

pub const SIZE: Vec2 = [600.0, 440.0];
pub const TOP: f32 = 180.0;
pub const CENTER: Vec2 = [300.0, 212.0];

const PRIMARY: [Primary; 5] =
    [Primary::Pen, Primary::Highlighter, Primary::Shapes, Primary::Text, Primary::Eraser];
pub const COLORS: [Color; 6] =
    [rgb(0xff453a), rgb(0xffd60a), rgb(0x30d158), rgb(0x0a84ff), rgb(0xbf5af2), rgb(0xffffff)];
const COLOR_NAMES: [&str; 6] = ["Red", "Yellow", "Green", "Blue", "Purple", "White"];
pub const WIDTHS: [f32; 3] = [3.0, 6.0, 12.0];

const DISC: f32 = 92.0;
/// Half the thickness of the palette, and the space between it and the pill or disc.
const BAND: f32 = 22.0;
const SPACE: f32 = 8.0;
/// Seconds that it stays open after the mouse left.
const LINGER: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primary {
    Pen,
    Highlighter,
    Shapes,
    Text,
    Eraser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// The dot with the current color. Switches draw mode.
    Core,
    Primary(Primary),
    Swatch(usize),
    Wheel,
    Hue,
    Shade,
    Width(usize),
    Opacity,
    Fades,
    /// One of the shapes, or of the two erasers.
    Tool(Tool),
    Undo,
    Clear,
    Pin,
}

/// What the app has to do after a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Draw(bool),
    Undo,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Pill,
    Disc,
}

/// The line that the options of a palette sit on: straight below the pill, or bent around the disc.
#[derive(Clone, Copy)]
enum Path {
    Row(Vec2),
    /// Radius, and the direction from the disc to the middle of the palette.
    Arc(f32, f32),
}

impl Path {
    /// Options read from left to right, wherever around the disc they are.
    fn turn(angle: f32) -> f32 {
        if angle.sin() >= -0.01 { -1.0 } else { 1.0 }
    }

    fn at(self, s: f32) -> Vec2 {
        match self {
            Path::Row([x, y]) => [x + s, y],
            Path::Arc(radius, angle) => {
                let (sin, cos) = (angle + Self::turn(angle) * s / radius).sin_cos();
                [CENTER[0] + radius * cos, CENTER[1] + radius * sin]
            }
        }
    }

    /// The opposite of `at`: how far along the line a point is, and how far beside it.
    fn locate(self, p: Vec2) -> Vec2 {
        match self {
            Path::Row([x, y]) => [p[0] - x, p[1] - y],
            Path::Arc(radius, angle) => {
                let (x, y) = (p[0] - CENTER[0], p[1] - CENTER[1]);
                let off = (y.atan2(x) - angle + PI).rem_euclid(TAU) - PI;
                [Self::turn(angle) * off * radius, x.hypot(y) - radius]
            }
        }
    }
}

struct Icon {
    x: Spring,
    y: Spring,
    size: Spring,
    goal: [f32; 3],
    /// Seconds until it starts moving to `goal`.
    delay: f32,
}

struct Choice {
    item: Item,
    s: f32,
    length: f32,
    appear: Spring,
    delay: f32,
}

pub struct Island {
    pub mode: Mode,
    pub drawing: bool,
    pub pinned: bool,
    /// Whether the real glass is behind the window. Without it the background has to be darker.
    pub glass: bool,
    primary: Primary,
    shape: Tool,
    eraser: Tool,
    swatch: Option<usize>,
    hue: f32,
    shade: f32,
    width: usize,
    opacity: f32,
    fades: bool,

    open: bool,
    palette: Option<Primary>,
    picking: bool,
    /// The direction in which the disc opens its palette.
    side: f32,
    notch: Option<Vec2>,
    linger: f32,
    pointer: Option<Vec2>,
    pressed: Option<Item>,

    /// Half width, half height, corner radius, middle.
    body: [Spring; 4],
    band: Spring,
    length: Spring,
    icons: [Icon; 5],
    core: [Spring; 3],
    options: Vec<Choice>,
    near: Spring,
    press: Spring,
    on: Spring,
    shown: Spring,
    tint: [Spring; 3],
    marker: [Spring; 2],
}

impl Island {
    pub fn new() -> Self {
        let icon = || Icon {
            x: Spring::new(CENTER[0]),
            y: Spring::new(TOP),
            size: Spring::new(0.0),
            goal: [0.0; 3],
            delay: 0.0,
        };
        let mut island = Self {
            mode: Mode::Pill,
            drawing: false,
            pinned: false,
            glass: true,
            primary: Primary::Pen,
            shape: Tool::Arrow,
            eraser: Tool::Eraser,
            swatch: Some(0),
            hue: 0.0,
            shade: 0.5,
            width: 1,
            opacity: 1.0,
            fades: false,
            open: false,
            palette: None,
            picking: false,
            side: FRAC_PI_2,
            notch: None,
            linger: 0.0,
            pointer: None,
            pressed: None,
            body: [Spring::new(20.0), Spring::new(4.0), Spring::new(4.0), Spring::new(TOP)],
            band: Spring::new(0.0),
            length: Spring::new(0.0),
            icons: std::array::from_fn(|_| icon()),
            core: [Spring::new(CENTER[0]), Spring::new(TOP), Spring::new(0.0)],
            options: Vec::new(),
            near: Spring::new(0.0),
            press: Spring::new(0.0),
            on: Spring::new(0.0),
            shown: Spring::new(0.0),
            tint: std::array::from_fn(|k| Spring::new(COLORS[0][k])),
            marker: [Spring::new(CENTER[0]), Spring::new(TOP)],
        };
        island.arrange();
        island.set_shown(true);
        island
    }

    // --- what is selected ---

    pub fn tool(&self) -> Tool {
        match self.primary {
            Primary::Pen => Tool::Pen,
            Primary::Highlighter => Tool::Highlighter,
            Primary::Shapes => self.shape,
            Primary::Text => Tool::Text,
            Primary::Eraser => self.eraser,
        }
    }

    fn base_color(&self) -> Color {
        self.swatch.map_or_else(|| hue_shade(self.hue, self.shade), |i| COLORS[i])
    }

    /// With the chosen opacity.
    pub fn color(&self) -> Color {
        let [r, g, b, _] = self.base_color();
        [r, g, b, self.opacity]
    }

    pub fn width(&self) -> f32 {
        WIDTHS[self.width]
    }

    pub fn fades(&self) -> bool {
        self.fades
    }

    fn is_selected(&self, item: Item) -> bool {
        match item {
            Item::Primary(p) => self.primary == p,
            Item::Swatch(i) => self.swatch == Some(i),
            Item::Wheel => self.picking || self.swatch.is_none(),
            Item::Width(i) => self.width == i,
            Item::Fades => self.fades,
            Item::Tool(tool) => self.tool() == tool,
            Item::Pin => self.pinned,
            _ => false,
        }
    }

    // --- layout ---

    /// The options of a palette and the space each one takes; None is a gap between groups.
    fn contents(&self, palette: Primary) -> Vec<(Option<Item>, f32)> {
        let tools = |tools: &[Tool]| tools.iter().map(|&t| (Some(Item::Tool(t)), 40.0)).collect::<Vec<_>>();
        let gap = (None, 12.0);
        match palette {
            Primary::Shapes => tools(&[Tool::Arrow, Tool::Rect, Tool::Ellipse, Tool::Line, Tool::Laser]),
            Primary::Eraser => {
                let mut all = tools(&[Tool::Eraser, Tool::PixelEraser]);
                all.push(gap);
                all.extend([Item::Undo, Item::Clear, Item::Pin].map(|i| (Some(i), 40.0)));
                all
            }
            Primary::Pen | Primary::Highlighter | Primary::Text => {
                let mut all = if self.picking {
                    vec![(Some(Item::Hue), 92.0), gap, (Some(Item::Shade), 60.0)]
                } else {
                    (0..COLORS.len()).map(|i| (Some(Item::Swatch(i)), 26.0)).collect()
                };
                all.push((Some(Item::Wheel), 34.0));
                all.push(gap);
                all.extend((0..WIDTHS.len()).map(|i| (Some(Item::Width(i)), 24.0)));
                all.extend([gap, (Some(Item::Opacity), 72.0)]);
                if palette != Primary::Text {
                    all.extend([(None, 6.0), (Some(Item::Fades), 34.0)]);
                }
                all
            }
        }
    }

    /// Space that the notch of the screen takes from the top of the pill.
    fn inset(&self) -> f32 {
        self.notch.map_or(0.0, |n| n[1])
    }

    /// Point all springs at where things belong now.
    fn arrange(&mut self) {
        let [cx, cy] = CENTER;
        let active = PRIMARY.iter().position(|&p| p == self.primary).expect("it is one of them");
        let inset = self.inset();
        // Half width, half height, corner radius; then the icons and the core as x, y, size.
        let (body, places, core): ([f32; 3], [[f32; 3]; 5], [f32; 3]) = match (self.mode, self.open) {
            (Mode::Pill, false) => {
                let half = self.notch.map_or(42.0, |n| n[0] / 2.0 + 44.0);
                let height = inset.max(32.0);
                let y = TOP + height / 2.0;
                let icon = [cx - half + 24.0, y, 0.0];
                ([half, height / 2.0, 14.0], [icon; 5], [cx + half - 21.0, y, 5.5])
            }
            (Mode::Pill, true) => {
                let y = TOP + inset + 31.0;
                let places = std::array::from_fn(|i| [cx - 152.0 + 34.0 + 50.0 * i as f32, y, 36.0]);
                ([152.0, 31.0 + inset / 2.0, 24.0], places, [cx + 152.0 - 27.0, y, 8.5])
            }
            (Mode::Disc, false) => ([27.0; 3], [[cx, cy, 0.0]; 5], [cx + 14.0, cy + 14.0, 5.0]),
            (Mode::Disc, true) => {
                let places = std::array::from_fn(|i| {
                    let (sin, cos) = (TAU * i as f32 / 5.0 - FRAC_PI_2).sin_cos();
                    [cx + 58.0 * cos, cy + 58.0 * sin, 38.0]
                });
                ([DISC; 3], places, [cx, cy, 16.0])
            }
        };
        let middle = if self.mode == Mode::Pill { TOP + body[1] } else { cy };
        for (spring, goal) in self.body.iter_mut().zip([body[0], body[1], body[2], middle]) {
            spring.to(goal);
        }
        for (spring, goal) in self.core.iter_mut().zip(core) {
            spring.to(goal);
        }
        for (i, icon) in self.icons.iter_mut().enumerate() {
            let mut goal = places[i];
            if !self.open && i == active {
                goal[2] = if self.mode == Mode::Pill { 24.0 } else { 34.0 };
            }
            if icon.goal != goal {
                icon.goal = goal;
                // Outwards from the active one when opening; all at once when closing.
                icon.delay = if self.open { 0.022 * i.abs_diff(active) as f32 } else { 0.0 };
            }
        }
        self.marker[0].to(places[active][0]);
        self.marker[1].to(places[active][1]);
    }

    fn set_open(&mut self, open: bool) {
        if !open {
            self.show_palette(None);
        }
        self.open = open;
        self.arrange();
    }

    fn show_palette(&mut self, palette: Option<Primary>) {
        self.palette = palette;
        let Some(palette) = palette else {
            self.picking = false;
            self.band.to(0.0);
            for option in &mut self.options {
                option.appear.to(0.0);
            }
            return;
        };
        let contents = self.contents(palette);
        let length: f32 = contents.iter().map(|c| c.1).sum();
        let mut s = -length / 2.0;
        let old = std::mem::take(&mut self.options);
        for (i, (item, room)) in contents.into_iter().enumerate() {
            if let Some(item) = item {
                // What was there already stays; the rest comes in one after the other.
                let kept = old.iter().find(|o| o.item == item && self.band.target > 0.0).map(|o| o.appear);
                let appear = kept.unwrap_or(Spring::new(0.0));
                let delay = 0.05 + 0.016 * i as f32;
                self.options.push(Choice { item, s: s + room / 2.0, length: room, appear, delay });
            }
            s += room;
        }
        if self.band.value < 0.05 {
            self.length = Spring::new(length * 0.6);
        }
        self.length.to(length);
        self.band.to(1.0);
    }

    fn path(&self) -> Path {
        let grown = self.band.value.clamp(0.0, 1.2);
        match self.mode {
            Mode::Pill => {
                let below = self.body[3].value + self.body[1].value;
                Path::Row([CENTER[0], below - BAND + (SPACE + 2.0 * BAND) * grown])
            }
            Mode::Disc => Path::Arc(DISC - BAND + (SPACE + 2.0 * BAND) * grown, self.side),
        }
    }

    /// The solid parts, for the glass behind them and to know what can be clicked.
    pub fn blobs(&self) -> Vec<Shape> {
        let [half_width, half_height, radius, middle] = self.body.each_ref().map(|s| s.value.max(1.0));
        let mut out = Vec::new();
        if self.shown.value < 0.02 {
            return out;
        }
        if self.band.value > 0.08 {
            let half = self.length.value / 2.0 + 6.0;
            let color = white(1.0);
            out.push(match self.path() {
                Path::Row(at) => Shape::rect(at, [half + BAND - 6.0, BAND], BAND, color),
                Path::Arc(r, side) => Shape::arc(CENTER, r, 2.0 * BAND, side, half / r, color),
            });
        }
        // The pill reaches above the edge of the screen, which leaves its upper corners square.
        let above = if self.mode == Mode::Pill { 24.0 } else { 0.0 };
        let half = [half_width, half_height + above / 2.0];
        let radius = radius.min(half[0]).min(half[1]);
        out.push(Shape::rect([CENTER[0], middle - above / 2.0], half, radius, white(1.0)));
        out.iter().map(|s| self.present(*s)).collect()
    }

    /// Everything grows out of one point when it is shown, and goes back into it when hidden.
    fn present(&self, shape: Shape) -> Shape {
        let k = self.shown.value.max(0.0);
        if k == 1.0 {
            return shape;
        }
        let from = if self.mode == Mode::Pill { [CENTER[0], TOP] } else { CENTER };
        let mut s = shape.scaled(k);
        s.geo[0] += from[0] * (1.0 - k);
        s.geo[1] += from[1] * (1.0 - k);
        if s.is_line() {
            s.geo[2] += from[0] * (1.0 - k);
            s.geo[3] += from[1] * (1.0 - k);
        }
        s
    }

    pub fn contains(&self, p: Vec2) -> bool {
        self.blobs().iter().any(|b| b.distance(p) <= 0.0) && (self.mode == Mode::Disc || p[1] >= TOP)
    }

    pub fn hit(&self, p: Vec2) -> Option<Item> {
        if self.palette.is_some() {
            let [s, off] = self.path().locate(p);
            if off.abs() <= BAND {
                let option = self.options.iter().find(|o| (o.s - s).abs() <= o.length / 2.0);
                if option.is_some() {
                    return option.map(|o| o.item);
                }
            }
        }
        if !self.open {
            return None;
        }
        let far = |x: f32, y: f32| (p[0] - x).hypot(p[1] - y);
        if far(self.core[0].target, self.core[1].target) <= self.core[2].target.max(8.0) + 6.0 {
            return Some(Item::Core);
        }
        let icon = self.icons.iter().position(|i| far(i.goal[0], i.goal[1]) <= 25.0);
        icon.map(|i| Item::Primary(PRIMARY[i]))
    }

    /// Where an item is, for its tooltip and for tests.
    pub fn place(&self, item: Item) -> Option<Vec2> {
        match item {
            Item::Core => Some([self.core[0].target, self.core[1].target]),
            Item::Primary(p) => {
                let icon = &self.icons[PRIMARY.iter().position(|&q| p == q)?];
                Some([icon.goal[0], icon.goal[1]])
            }
            _ => self.options.iter().find(|o| o.item == item).map(|o| self.path().at(o.s)),
        }
    }

    pub fn tooltip(&self, item: Item) -> &'static str {
        match item {
            Item::Core if self.drawing => "Drawing - click to use your apps again",
            Item::Core => "Clicks pass through - click to start drawing",
            Item::Primary(p) => ["Pen", "Highlighter", "Shapes", "Text", "Eraser"][p as usize],
            Item::Swatch(i) => COLOR_NAMES[i],
            Item::Wheel if self.picking => "Back to the colors",
            Item::Wheel => "More colors",
            Item::Hue => "Color",
            Item::Shade => "Darker or lighter",
            Item::Width(i) => ["Small", "Medium", "Large"][i],
            Item::Opacity => "Opacity",
            Item::Fades => "Ink fades by itself",
            Item::Tool(tool) => match tool {
                Tool::Arrow => "Arrow",
                Tool::Rect => "Rectangle",
                Tool::Ellipse => "Circle",
                Tool::Line => "Line",
                Tool::Laser => "Laser pointer",
                Tool::Eraser => "Erase whole strokes",
                _ => "Erase like a rubber",
            },
            Item::Undo => "Undo",
            Item::Clear => "Clear all",
            Item::Pin => "Stay open while drawing",
        }
    }

    // --- what happens to it ---

    pub fn pointer(&mut self, at: Option<Vec2>) {
        self.near.to(if at.is_some() { 1.0 } else { 0.0 });
        self.linger = LINGER;
        if at.is_some() {
            self.pointer = at;
            if !self.open {
                self.set_open(true);
            }
        }
    }

    pub fn press(&mut self, item: Option<Item>) {
        if item.is_some() {
            self.pressed = item;
        }
        self.press.to(if item.is_some() { 1.0 } else { 0.0 });
    }

    /// Open for a moment, without the mouse.
    pub fn wake(&mut self) {
        self.linger = 2.5;
        self.set_open(true);
    }

    /// Get out of the way.
    pub fn draw_started(&mut self) {
        if !self.pinned {
            self.set_open(false);
        }
    }

    pub fn set_drawing(&mut self, on: bool) {
        self.drawing = on;
        self.on.to(if on { 1.0 } else { 0.0 });
        if !on {
            self.show_palette(None);
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            // The palette changes from straight to round, which can't be shown as one movement.
            self.show_palette(None);
            self.band = Spring::new(0.0);
            self.mode = mode;
            self.arrange();
        }
    }

    /// The disc opens its palette towards this direction, an angle clockwise from the right.
    pub fn set_side(&mut self, angle: f32) {
        if self.palette.is_none() {
            self.side = angle;
        }
    }

    pub fn set_notch(&mut self, notch: Option<Vec2>) {
        self.notch = notch;
        self.arrange();
    }

    pub fn set_shown(&mut self, shown: bool) {
        self.shown.to(if shown { 1.0 } else { 0.0 });
        if !shown {
            self.set_open(false);
        }
    }

    pub fn is_shown(&self) -> bool {
        self.shown.target > 0.0
    }

    pub fn is_gone(&self) -> bool {
        !self.is_shown() && self.shown.value < 0.02
    }

    fn update_tint(&mut self) {
        let color = self.base_color();
        for (spring, c) in self.tint.iter_mut().zip(color) {
            spring.to(c);
        }
    }

    pub fn is_slider(item: Item) -> bool {
        matches!(item, Item::Hue | Item::Shade | Item::Opacity)
    }

    /// Set a slider to where the mouse is.
    pub fn slide(&mut self, item: Item, p: Vec2) {
        let Some(option) = self.options.iter().find(|o| o.item == item) else { return };
        let half = option.length / 2.0 - 8.0;
        let value = ((self.path().locate(p)[0] - option.s) / half / 2.0 + 0.5).clamp(0.0, 1.0);
        match item {
            Item::Opacity => self.opacity = 0.1 + 0.9 * value,
            Item::Hue | Item::Shade => {
                if item == Item::Hue {
                    self.hue = value;
                } else {
                    self.shade = value;
                }
                self.swatch = None;
                self.update_tint();
            }
            _ => {}
        }
    }

    pub fn click(&mut self, item: Item) -> Option<Command> {
        match item {
            Item::Core => return Some(Command::Draw(!self.drawing)),
            Item::Primary(p) => {
                if self.drawing && self.primary == p && self.palette.is_some() {
                    return Some(Command::Draw(false)); // clicking the open tool puts it away
                }
                self.primary = p;
                self.picking = false;
                self.set_open(true);
                self.show_palette(Some(p));
                if !self.drawing {
                    return Some(Command::Draw(true)); // picking a tool means you want to draw
                }
            }
            Item::Swatch(i) => {
                self.swatch = Some(i);
                self.update_tint();
            }
            Item::Wheel => {
                self.picking = !self.picking;
                self.show_palette(self.palette);
            }
            Item::Width(i) => self.width = i,
            Item::Fades => self.fades = !self.fades,
            Item::Tool(tool @ (Tool::Eraser | Tool::PixelEraser)) => self.eraser = tool,
            Item::Tool(tool) => self.shape = tool,
            Item::Undo => return Some(Command::Undo),
            Item::Clear => return Some(Command::Clear),
            Item::Pin => self.pinned = !self.pinned,
            Item::Hue | Item::Shade | Item::Opacity => {}
        }
        None
    }

    /// Returns true while something is animating.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut busy = false;
        let waits = self.open && self.near.target == 0.0 && self.palette.is_none() && !self.pinned;
        if waits && self.pressed.is_none_or(|_| self.press.target == 0.0) {
            busy = true;
            self.linger -= dt;
            if self.linger <= 0.0 {
                self.set_open(false);
            }
        }
        for icon in &mut self.icons {
            icon.delay -= dt;
            if icon.delay <= 0.0 {
                let [x, y, size] = icon.goal;
                icon.x.to(x);
                icon.y.to(y);
                icon.size.to(size);
            } else {
                busy = true;
            }
            busy |= icon.x.step(dt) | icon.y.step(dt) | icon.size.step(dt);
        }
        for option in &mut self.options {
            option.delay -= dt;
            if self.palette.is_some() && option.appear.target == 0.0 {
                busy = true;
                if option.delay <= 0.0 {
                    option.appear.to(1.0);
                }
            }
            busy |= option.appear.step(dt);
        }
        let rest = [
            &mut self.band,
            &mut self.length,
            &mut self.near,
            &mut self.press,
            &mut self.on,
            &mut self.shown,
        ];
        let all = rest.into_iter().chain(&mut self.body).chain(&mut self.core).chain(&mut self.tint);
        for spring in all.chain(&mut self.marker) {
            busy |= spring.step(dt);
        }
        if self.palette.is_none() && self.band.value == 0.0 {
            self.options.clear();
        }
        busy
    }

    // --- drawing ---

    /// `k` is the number of physical pixels in a logical one.
    pub fn emit(&self, out: &mut Vec<Shape>, k: f32) {
        let mut shapes = Vec::new();
        let fill = if self.glass { 0.62 } else { 0.93 };
        for blob in self.blobs() {
            let dark = [0.05, 0.05, 0.08, fill];
            shapes.push(blob.color(dark).gradient([0.10, 0.10, 0.15, fill]));
            shapes.push(blob.grown(-0.6).color(white(0.42)).gradient(white(0.08)).outline(1.0));
        }
        let mut inner = Vec::new();
        self.emit_core(&mut inner);
        self.emit_icons(&mut inner);
        self.emit_options(&mut inner);
        shapes.extend(inner.into_iter().map(|s| self.present(s)));
        out.extend(shapes.into_iter().map(|s| s.scaled(k)));
    }

    fn tint(&self) -> Color {
        [self.tint[0].value, self.tint[1].value, self.tint[2].value, 1.0]
    }

    /// Like the Dock: things grow when the mouse comes near, and lean towards it. Returns how much.
    fn magnet(&self, at: Vec2, reach: f32) -> (f32, Vec2) {
        let Some(p) = self.pointer else { return (0.0, [0.0; 2]) };
        let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
        let pull = self.near.value.max(0.0) * (-(dx * dx + dy * dy) / (reach * reach)).exp();
        (pull, [dx * 0.10 * pull, dy * 0.10 * pull])
    }

    fn squeeze(&self, item: Item) -> f32 {
        if self.pressed == Some(item) { 1.0 - 0.14 * self.press.value } else { 1.0 }
    }

    fn emit_core(&self, out: &mut Vec<Shape>) {
        let [x, y, radius] = self.core.each_ref().map(|s| s.value);
        let at = [x, y];
        let (pull, _) = self.magnet(at, 22.0);
        let radius = radius.max(0.0) * (1.0 + 0.2 * pull) * self.squeeze(Item::Core);
        let (tint, on) = (self.tint(), self.on.value.clamp(0.0, 1.0));
        // A full, glowing dot while drawing; an empty ring while clicks pass through.
        out.push(Shape::dot(at, radius, tint).soft(radius * 1.8).fade(0.8 * on));
        out.push(Shape::dot(at, radius, tint).fade(0.18 + 0.82 * on));
        out.push(Shape::rect(at, [radius; 2], radius, tint).outline(1.6));
        out.push(Shape::rect(at, [radius + 1.6; 2], radius + 1.6, white(0.30)).outline(0.8));
    }

    fn emit_icons(&self, out: &mut Vec<Shape>) {
        let open = ((self.icons[0].size.value.min(self.icons[4].size.value) - 20.0) / 14.0).clamp(0.0, 1.0);
        let marker = self.marker.each_ref().map(|s| s.value);
        out.push(Shape::rect(marker, [22.0; 2], 13.0, white(0.13)).gradient(white(0.05)).fade(open));
        out.push(Shape::dot([marker[0], marker[1] + 18.0], 12.0, self.tint()).soft(20.0).fade(0.35 * open));
        const ART: [Art; 5] = [Art::Pen, Art::Highlighter, Art::Shapes, Art::Text, Art::Eraser];
        for (i, icon) in self.icons.iter().enumerate() {
            let at = [icon.x.value, icon.y.value];
            let (pull, lean) = self.magnet(at, 34.0);
            let grow = (1.0 + 0.34 * pull * open) * self.squeeze(Item::Primary(PRIMARY[i]));
            let size = icon.size.value.max(0.0) * grow;
            if size > 0.5 {
                let at = [at[0] + lean[0] * open, at[1] + lean[1] * open];
                out.push(Shape::image(at, size / 2.0, ART[i] as usize));
            }
        }
    }

    fn emit_options(&self, out: &mut Vec<Shape>) {
        let path = self.path();
        for option in &self.options {
            let (item, appear) = (option.item, option.appear.value.max(0.0));
            let at = path.at(option.s);
            let (pull, _) = self.magnet(at, 24.0);
            let k = appear * (1.0 + 0.16 * pull) * self.squeeze(item);
            let first = out.len();
            let picked = self.is_selected(item);
            let back = |out: &mut Vec<Shape>| {
                if picked {
                    out.push(Shape::rect(at, [17.0 * k; 2], 10.0 * k, white(0.20)));
                }
            };
            let ring = |color, radius: f32| Shape::rect(at, [radius; 2], radius, color);
            match item {
                Item::Swatch(i) => {
                    out.push(Shape::dot(at, 8.5 * k, COLORS[i]));
                    out.push(ring(white(0.35), 8.5 * k).outline(0.8));
                    if picked {
                        out.push(ring(white(0.95), 11.4 * k).outline(1.7));
                    }
                }
                Item::Width(i) => {
                    if picked {
                        out.push(Shape::dot(at, 11.5 * k, white(0.20)));
                    }
                    out.push(Shape::dot(at, (2.2 + 1.9 * i as f32) * k, white(0.95)));
                }
                Item::Hue | Item::Shade | Item::Opacity => self.emit_slider(out, option, path, k),
                Item::Fades => {
                    back(out);
                    // A trail that thins out towards where it began.
                    for i in 0..=12 {
                        let t = i as f32 / 12.0;
                        let p = [at[0] + (t - 0.5) * 18.0 * k, at[1] - 4.5 * k * (t * 6.0).sin()];
                        out.push(Shape::dot(p, (0.6 + 1.5 * t) * k, white(0.25 + 0.75 * t)));
                    }
                }
                _ => {
                    back(out);
                    let art = match item {
                        Item::Wheel => Art::Wheel,
                        Item::Undo => Art::Undo,
                        Item::Clear => Art::Clear,
                        Item::Pin => Art::Pin,
                        Item::Tool(Tool::Arrow) => Art::Arrow,
                        Item::Tool(Tool::Rect) => Art::Rect,
                        Item::Tool(Tool::Ellipse) => Art::Circle,
                        Item::Tool(Tool::Line) => Art::Line,
                        Item::Tool(Tool::Laser) => Art::Laser,
                        Item::Tool(Tool::PixelEraser) => Art::Pixels,
                        _ => Art::Eraser,
                    };
                    out.push(Shape::image(at, 13.0 * k, art as usize));
                }
            }
            for shape in &mut out[first..] {
                *shape = shape.fade(appear.min(1.0));
            }
        }
    }

    fn emit_slider(&self, out: &mut Vec<Shape>, option: &Choice, path: Path, k: f32) {
        const STEPS: usize = 28;
        let half = option.length / 2.0 - 8.0;
        let at = |t: f32| path.at(option.s + (t * 2.0 - 1.0) * half);
        let [r, g, b, _] = self.base_color();
        let color = |t: f32| match option.item {
            Item::Hue => hue_shade(t, 0.5),
            Item::Shade => hue_shade(self.hue, t),
            _ => [r, g, b, 0.12 + 0.88 * t],
        };
        for i in 0..STEPS {
            let (a, b) = (i as f32 / STEPS as f32, (i + 1) as f32 / STEPS as f32);
            let piece = Shape::line(at(a), at(b), 7.0 * k, color((a + b) / 2.0));
            out.push(piece.blend(crate::shape::Blend::Merged));
        }
        let value = match option.item {
            Item::Hue => self.hue,
            Item::Shade => self.shade,
            _ => (self.opacity - 0.1) / 0.9,
        };
        out.push(Shape::dot(at(value), 7.0 * k, [0.0, 0.0, 0.0, 0.35]).soft(4.0));
        out.push(Shape::dot(at(value), 6.0 * k, white(1.0)));
    }
}

/// `shade` goes from black over the pure color to white.
fn hue_shade(hue: f32, shade: f32) -> Color {
    let channel = |shift: f32| {
        let t = (hue * 6.0 + shift).rem_euclid(6.0);
        ((t - 3.0).abs() - 1.0).clamp(0.0, 1.0)
    };
    let (dark, light) = ((shade * 2.0).min(1.0), (shade * 2.0 - 1.0).max(0.0));
    let [r, g, b] = [0.0, 4.0, 2.0].map(|s| {
        let c = channel(s) * dark;
        c + (1.0 - c) * light
    });
    [r, g, b, 1.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(island: &mut Island) -> usize {
        (0..900).take_while(|_| island.step(1.0 / 60.0)).count()
    }

    fn at(island: &Island, item: Item) -> Vec2 {
        island.place(item).unwrap_or_else(|| panic!("{item:?} is not there"))
    }

    /// Opened under the mouse, in both forms.
    fn opened() -> [Island; 2] {
        [Mode::Pill, Mode::Disc].map(|mode| {
            let mut island = Island::new();
            island.set_mode(mode);
            island.pointer(Some(CENTER));
            settle(&mut island);
            island
        })
    }

    #[test]
    fn it_opens_under_the_mouse_and_closes_after_it() {
        for mut island in opened() {
            let open = island.blobs()[0].polygon(0.0);
            assert_eq!(island.hit(at(&island, Item::Core)), Some(Item::Core));
            island.pointer(None);
            settle(&mut island);
            assert_ne!(island.blobs()[0].polygon(0.0), open);
            assert_eq!(island.hit(at(&island, Item::Core)), None);
        }
    }

    #[test]
    fn every_option_of_every_tool_can_be_hit_and_stays_on_the_glass() {
        for mut island in opened() {
            for side in [FRAC_PI_2, -FRAC_PI_2, 0.0, PI, 2.4] {
                for primary in PRIMARY {
                    island.show_palette(None);
                    island.set_side(side);
                    let at_icon = at(&island, Item::Primary(primary));
                    assert_eq!(island.hit(at_icon), Some(Item::Primary(primary)));
                    island.click(Item::Primary(primary));
                    settle(&mut island);
                    for picking in [false, true] {
                        assert!(!island.options.is_empty());
                        for option in &island.options {
                            let p = at(&island, option.item);
                            assert_eq!(island.hit(p), Some(option.item), "{side} {primary:?}");
                            assert!(island.contains(p) && !island.tooltip(option.item).is_empty());
                        }
                        for p in island.blobs().iter().flat_map(|b| b.polygon(0.0)) {
                            assert!(
                                (0.0..=SIZE[0]).contains(&p[0]) && (0.0..=SIZE[1]).contains(&p[1]),
                                "{p:?}"
                            );
                        }
                        if !picking && island.options.iter().any(|o| o.item == Item::Wheel) {
                            island.click(Item::Wheel);
                            settle(&mut island);
                        }
                    }
                    island.picking = false;
                }
            }
        }
    }

    #[test]
    fn options_around_the_disc_read_from_left_to_right() {
        for side in [FRAC_PI_2, -FRAC_PI_2] {
            let path = Path::Arc(130.0, side);
            assert!(path.at(-40.0)[0] < path.at(40.0)[0]);
            let [s, off] = path.locate(path.at(33.0));
            assert!((s - 33.0).abs() < 0.01 && off.abs() < 0.01);
        }
    }

    #[test]
    fn picking_a_tool_draws_and_clicking_it_again_stops() {
        let [mut island, _] = opened();
        let shapes = Item::Primary(Primary::Shapes);
        assert_eq!(island.click(shapes), Some(Command::Draw(true)));
        island.set_drawing(true);
        assert_eq!(island.tool(), Tool::Arrow);
        island.click(Item::Tool(Tool::Laser));
        assert_eq!(island.tool(), Tool::Laser);
        assert_eq!(island.click(shapes), Some(Command::Draw(false)));
        island.set_drawing(false);
        settle(&mut island);
        assert!(island.options.is_empty());
        assert_eq!(island.click(Item::Core), Some(Command::Draw(true)));
    }

    #[test]
    fn it_gets_out_of_the_way_when_drawing_starts_unless_pinned() {
        for mut island in opened() {
            island.click(Item::Primary(Primary::Eraser));
            island.click(Item::Pin);
            island.draw_started();
            assert!(island.open && island.palette.is_some());
            island.click(Item::Pin);
            island.draw_started();
            assert!(!island.open && island.palette.is_none());
        }
    }

    #[test]
    fn sliders_follow_the_mouse() {
        let [mut island, _] = opened();
        island.click(Item::Primary(Primary::Pen));
        settle(&mut island);
        let [x, y] = at(&island, Item::Opacity);
        island.slide(Item::Opacity, [x - 200.0, y]);
        assert_eq!(island.color()[3], 0.1);
        island.slide(Item::Opacity, [x + 200.0, y]);
        assert_eq!(island.color()[3], 1.0);
        island.click(Item::Wheel);
        settle(&mut island);
        let [x, y] = at(&island, Item::Hue);
        island.slide(Item::Hue, [x, y]);
        assert_eq!(island.color(), [0.0, 1.0, 1.0, 1.0], "cyan is halfway around");
        island.click(Item::Swatch(0));
        assert_eq!(island.color(), COLORS[0]);
    }

    #[test]
    fn hues_go_around_the_circle() {
        let close = |a: Color, b: Color| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
        assert!(close(hue_shade(0.0, 0.5), [1.0, 0.0, 0.0, 1.0]));
        assert!(close(hue_shade(1.0 / 3.0, 0.5), [0.0, 1.0, 0.0, 1.0]));
        assert!(close(hue_shade(2.0 / 3.0, 0.5), [0.0, 0.0, 1.0, 1.0]));
        assert!(close(hue_shade(0.4, 0.0), [0.0, 0.0, 0.0, 1.0]));
        assert!(close(hue_shade(0.4, 1.0), [1.0; 4]));
    }

    #[test]
    fn it_comes_to_rest_so_that_idling_costs_nothing() {
        for mut island in opened() {
            island.click(Item::Primary(Primary::Highlighter));
            island.set_drawing(true);
            assert!(settle(&mut island) < 240);
            island.draw_started();
            assert!(settle(&mut island) < 240);
            island.wake();
            assert!(settle(&mut island) < 420);
        }
    }

    #[test]
    fn hiding_leaves_nothing_and_showing_brings_it_back() {
        for mut island in opened() {
            island.set_shown(false);
            settle(&mut island);
            assert!(island.is_gone() && island.blobs().is_empty());
            island.set_shown(true);
            settle(&mut island);
            assert!(!island.is_gone() && !island.blobs().is_empty());
        }
    }

    #[test]
    fn beside_a_notch_the_pill_keeps_clear_of_it() {
        let mut island = Island::new();
        island.set_notch(Some([200.0, 34.0]));
        settle(&mut island);
        let active = &island.icons[0];
        assert!(active.x.value + 12.0 < CENTER[0] - 100.0);
        assert!(island.core[0].value - 6.0 > CENTER[0] + 100.0);
        island.pointer(Some(CENTER));
        settle(&mut island);
        assert!(island.icons[0].y.value - 18.0 >= TOP + 34.0, "opened, everything is below it");
    }
}
