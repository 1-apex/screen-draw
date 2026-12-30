//! The toolbar: layout, hit testing and animation. Knows nothing about windows or the GPU.

use crate::anim::Spring;
use crate::icons::Icon;
use crate::ink::Tool;
use crate::shape::{Color, Shape, Vec2, rgb, white};

const TOOLS: [Tool; 8] = [
    Tool::Pen,
    Tool::Fading,
    Tool::Highlighter,
    Tool::Line,
    Tool::Arrow,
    Tool::Rect,
    Tool::Ellipse,
    Tool::Eraser,
];
pub const COLORS: [Color; 7] =
    [rgb(0xff453a), rgb(0xffd60a), rgb(0x30d158), rgb(0x0a84ff), rgb(0xbf5af2), rgb(0xffffff), rgb(0x1c1c1e)];
pub const WIDTHS: [f32; 3] = [3.0, 6.0, 12.0];

/// Logical pixels.
pub const WIDTH: f32 = 54.0;
const TOP: f32 = 22.0;
const BOTTOM: f32 = 8.0;
const GAP: f32 = 9.0;
const CORNER: f32 = 8.0; // what Windows 11 rounds the window to

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Toggle,
    Tool(Tool),
    Color(usize),
    Size(usize),
    Undo,
    Clear,
    Hide,
    Quit,
}

impl Item {
    pub fn tooltip(self, drawing: bool) -> &'static str {
        match self {
            Item::Toggle if drawing => "Drawing - click to use your apps again",
            Item::Toggle => "Clicks pass through - click to start drawing",
            Item::Tool(Tool::Pen) => "Pen",
            Item::Tool(Tool::Fading) => "Fading ink (disappears by itself)",
            Item::Tool(Tool::Highlighter) => "Highlighter",
            Item::Tool(Tool::Line) => "Line",
            Item::Tool(Tool::Arrow) => "Arrow",
            Item::Tool(Tool::Rect) => "Rectangle",
            Item::Tool(Tool::Ellipse) => "Ellipse",
            Item::Tool(Tool::Eraser) => "Eraser (removes whole strokes)",
            Item::Color(i) => ["Red", "Yellow", "Green", "Blue", "Purple", "White", "Black"][i],
            Item::Size(i) => ["Small", "Medium", "Large"][i],
            Item::Undo => "Undo",
            Item::Clear => "Clear all",
            Item::Hide => "Hide to tray (drawings stay)",
            Item::Quit => "Quit",
        }
    }
}

struct Slot {
    item: Item,
    y: f32,
    height: f32,
    hover: Spring,
    press: Spring,
    appear: Spring,
}

pub struct Toolbar {
    slots: Vec<Slot>,
    separators: Vec<f32>,
    pub height: f32,
    pub drawing: bool,
    pub tool: Tool,
    pub color: usize,
    pub size: usize,
    on: Spring,
    tool_y: Spring,
    color_y: Spring,
    size_y: Spring,
    tint: [Spring; 3],
    sheen: Spring,
    pointer: Vec2,
    open: bool,
    age: f32,
}

impl Toolbar {
    pub fn new() -> Self {
        let groups: [Vec<(Item, f32)>; 5] = [
            vec![(Item::Toggle, 38.0)],
            TOOLS.map(|t| (Item::Tool(t), 31.0)).to_vec(),
            (0..COLORS.len()).map(|i| (Item::Color(i), 26.0)).collect(),
            (0..WIDTHS.len()).map(|i| (Item::Size(i), 27.0)).collect(),
            [Item::Undo, Item::Clear, Item::Hide, Item::Quit].map(|i| (i, 30.0)).to_vec(),
        ];
        let (mut y, mut slots, mut separators) = (TOP, Vec::new(), Vec::new());
        for (g, group) in groups.into_iter().enumerate() {
            if g > 0 {
                separators.push(y + GAP / 2.0);
                y += GAP;
            }
            for (item, height) in group {
                slots.push(Slot {
                    item,
                    y: y + height / 2.0,
                    height,
                    hover: Spring::new(0.0, 420.0, 0.1),
                    press: Spring::new(0.0, 900.0, 0.35),
                    appear: Spring::new(0.0, 260.0, 0.42),
                });
                y += height;
            }
        }
        let (tool, color, size) = (Tool::Pen, 0, 1);
        let y_of = |item| slots.iter().find(|s| s.item == item).expect("every item has a slot").y;
        let marker = |item| Spring::new(y_of(item), 380.0, 0.32);
        Self {
            tool_y: marker(Item::Tool(tool)),
            color_y: marker(Item::Color(color)),
            size_y: marker(Item::Size(size)),
            slots,
            separators,
            height: y + BOTTOM,
            drawing: false,
            tool,
            color,
            size,
            on: Spring::new(0.0, 260.0, 0.3),
            tint: std::array::from_fn(|k| Spring::new(COLORS[color][k], 200.0, 0.0)),
            sheen: Spring::new(0.0, 160.0, 0.0),
            pointer: [WIDTH / 2.0, 0.0],
            open: true,
            age: 0.0,
        }
    }

    pub fn y_of(&self, item: Item) -> f32 {
        self.slots.iter().find(|s| s.item == item).expect("every item has a slot").y
    }

    /// What is at this point (logical pixels)? None is the background, which drags the toolbar.
    pub fn hit(&self, at: Vec2) -> Option<Item> {
        if !(6.0..=WIDTH - 6.0).contains(&at[0]) {
            return None;
        }
        self.slots.iter().find(|s| (at[1] - s.y).abs() <= s.height / 2.0).map(|s| s.item)
    }

    pub fn pointer(&mut self, at: Option<Vec2>) {
        let over = at.and_then(|p| self.hit(p));
        for s in &mut self.slots {
            s.hover.to(if Some(s.item) == over { 1.0 } else { 0.0 });
        }
        self.sheen.to(if at.is_some() { 1.0 } else { 0.0 });
        if let Some(p) = at {
            self.pointer = p;
        }
    }

    pub fn press(&mut self, item: Option<Item>) {
        for s in &mut self.slots {
            s.press.to(if Some(s.item) == item { 1.0 } else { 0.0 });
        }
    }

    pub fn set_drawing(&mut self, on: bool) {
        self.drawing = on;
        self.on.to(if on { 1.0 } else { 0.0 });
    }

    pub fn pick_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.tool_y.to(self.y_of(Item::Tool(tool)));
    }

    /// Picking a color while erasing goes back to the pen.
    pub fn pick_color(&mut self, i: usize) {
        if self.tool == Tool::Eraser {
            self.pick_tool(Tool::Pen);
        }
        self.color = i;
        self.color_y.to(self.y_of(Item::Color(i)));
        for (spring, &c) in self.tint.iter_mut().zip(&COLORS[i]) {
            spring.to(c);
        }
    }

    pub fn pick_size(&mut self, i: usize) {
        self.size = i;
        self.size_y.to(self.y_of(Item::Size(i)));
    }

    /// Play the opening animation, or pack everything away. `is_packed` tells when that is done.
    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.age = 0.0;
        if !open {
            self.pointer(None);
            for s in &mut self.slots {
                s.appear.to(0.0);
            }
        }
    }

    pub fn is_packed(&self) -> bool {
        !self.open && self.slots.iter().all(|s| s.appear.value < 0.05)
    }

    /// Returns true while something is animating.
    pub fn step(&mut self, dt: f32) -> bool {
        self.age += dt;
        let mut busy = false;
        for (i, s) in self.slots.iter_mut().enumerate() {
            if self.open && s.appear.target == 0.0 {
                busy = true;
                if self.age > 0.10 + i as f32 * 0.018 {
                    s.appear.to(1.0);
                }
            }
            busy |= s.hover.step(dt) | s.press.step(dt) | s.appear.step(dt);
        }
        let markers = [&mut self.tool_y, &mut self.color_y, &mut self.size_y];
        for spring in markers.into_iter().chain([&mut self.on, &mut self.sheen]).chain(&mut self.tint) {
            busy |= spring.step(dt);
        }
        busy
    }

    /// `k` is the number of physical pixels in a logical one.
    pub fn emit(&self, out: &mut Vec<Shape>, k: f32) {
        let cx = WIDTH / 2.0;
        let rect = |c: Vec2, half: Vec2, r: f32, color: Color| {
            Shape::rect([c[0] * k, c[1] * k], [half[0] * k, half[1] * k], r * k, color)
        };
        let (middle, half) = ([cx, self.height / 2.0], [cx, self.height / 2.0]);

        // The glass itself is the system blur behind the window; this adds light to it.
        out.push(rect(middle, half, CORNER, white(0.10)).gradient(white(0.02)));
        let glow = Shape::dot([self.pointer[0] * k, self.pointer[1] * k], 6.0 * k, white(0.20));
        out.push(glow.soft(90.0 * k).fade(self.sheen.value));
        let edge = rect(middle, [half[0] - 0.75, half[1] - 0.75], CORNER - 0.75, white(0.42));
        out.push(edge.gradient(white(0.10)).outline(k));
        for dx in [-5.0, 0.0, 5.0] {
            out.push(Shape::dot([(cx + dx) * k, 11.0 * k], 1.4 * k, white(0.55)));
        }
        for &y in &self.separators {
            out.push(rect([cx, y], [15.0, 0.5], 0.0, white(0.16)));
        }

        // The markers of what is selected slide from one item to the next.
        let shown = |item| {
            let slot = self.slots.iter().find(|s| s.item == item);
            slot.map_or(0.0, |s| s.appear.value.clamp(0.0, 1.0))
        };
        let marker = rect([cx, self.tool_y.value], [18.0, 14.5], 8.0, white(0.26));
        out.push(marker.fade(shown(Item::Tool(self.tool))));
        let marker = rect([cx, self.size_y.value], [17.0, 12.5], 8.0, white(0.20));
        out.push(marker.fade(shown(Item::Size(self.size))));

        let ink = [self.tint[0].value, self.tint[1].value, self.tint[2].value, 1.0];
        for s in &self.slots {
            let scale = s.appear.value.max(0.0) * (1.0 + 0.10 * s.hover.value) * (1.0 - 0.14 * s.press.value);
            let alpha = s.appear.value.clamp(0.0, 1.0);
            let hover = s.hover.value.clamp(0.0, 1.0) * alpha;
            let c = [cx, s.y];
            let center = [c[0] * k, c[1] * k];
            let icon = |out| Icon {
                out,
                center,
                unit: 0.86 * scale * k,
                alpha: alpha * 0.95,
                fg: white(1.0),
                accent: ink,
            };
            match s.item {
                Item::Toggle => {
                    let on = self.on.value.clamp(0.0, 1.0);
                    let button = |color| rect(c, [19.0 * scale, 17.0 * scale], 11.0 * scale, color);
                    out.push(button(rgb(0x6a6cff)).soft(16.0 * k).fade(0.75 * on * alpha));
                    out.push(button(white(0.12 + 0.10 * hover)).fade(alpha * (1.0 - on)));
                    out.push(button(rgb(0x7b5cff)).gradient(rgb(0x2f8bff)).fade(on * alpha));
                    icon(out).mode(self.on.value);
                }
                Item::Color(i) => {
                    let r = 8.0 * scale;
                    if hover > 0.0 {
                        out.push(Shape::dot(center, r * k, COLORS[i]).soft(14.0 * k).fade(0.6 * hover));
                    }
                    out.push(Shape::dot(center, r * k, COLORS[i]).fade(alpha));
                    out.push(rect(c, [r, r], r, white(0.35 * alpha)).outline(k));
                }
                Item::Size(i) => {
                    let r = (4.0 + WIDTHS[i]).min(16.0) / 2.0 * scale;
                    out.push(Shape::dot(center, r * k, ink).fade(alpha));
                    out.push(rect(c, [r, r], r, white(0.30 * alpha)).outline(k));
                }
                item => {
                    let danger = matches!(item, Item::Clear | Item::Quit);
                    let back = if danger { [1.0, 0.27, 0.23, 0.55] } else { white(0.13) };
                    out.push(rect(c, [18.0 * scale, 14.5 * scale], 8.0, back).fade(hover));
                    match item {
                        Item::Tool(tool) => icon(out).tool(tool),
                        Item::Undo => icon(out).undo(),
                        Item::Clear => icon(out).trash(),
                        Item::Hide => icon(out).hide(),
                        _ => icon(out).power(),
                    }
                }
            }
        }
        let ring = rect([cx, self.color_y.value], [11.2, 11.2], 11.2, white(0.95)).outline(1.8 * k);
        out.push(ring.fade(shown(Item::Color(self.color))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(bar: &mut Toolbar) -> usize {
        (0..600).take_while(|_| bar.step(1.0 / 60.0)).count()
    }

    #[test]
    fn every_item_can_be_hit_at_its_center_and_nothing_overlaps() {
        let bar = Toolbar::new();
        for s in &bar.slots {
            assert_eq!(bar.hit([WIDTH / 2.0, s.y]), Some(s.item));
            assert!(!s.item.tooltip(false).is_empty());
        }
        for pair in bar.slots.windows(2) {
            assert!(pair[0].y + pair[0].height / 2.0 <= pair[1].y - pair[1].height / 2.0);
        }
    }

    #[test]
    fn the_grip_and_edges_are_for_dragging() {
        let bar = Toolbar::new();
        assert_eq!(bar.hit([WIDTH / 2.0, 8.0]), None);
        assert_eq!(bar.hit([1.0, bar.y_of(Item::Quit)]), None);
        assert_eq!(bar.hit([WIDTH / 2.0, bar.height - 1.0]), None);
    }

    #[test]
    fn animations_stop_so_an_idle_toolbar_costs_nothing() {
        let mut bar = Toolbar::new();
        assert!(settle(&mut bar) < 240);
        bar.pick_tool(Tool::Eraser);
        bar.pick_color(6);
        bar.pick_size(2);
        bar.set_drawing(true);
        bar.pointer(Some([WIDTH / 2.0, bar.y_of(Item::Quit)]));
        assert!(settle(&mut bar) < 240);
        assert_eq!(bar.color_y.value, bar.y_of(Item::Color(6)));
    }

    #[test]
    fn picking_a_color_leaves_the_eraser_but_no_other_tool() {
        let mut bar = Toolbar::new();
        for (tool, after) in [(Tool::Eraser, Tool::Pen), (Tool::Arrow, Tool::Arrow)] {
            bar.pick_tool(tool);
            bar.pick_color(3);
            assert_eq!(bar.tool, after);
        }
    }

    #[test]
    fn it_packs_away_and_opens_again() {
        let mut bar = Toolbar::new();
        for open in [true, false, true] {
            bar.set_open(open);
            assert!(settle(&mut bar) < 240);
            assert_eq!(bar.is_packed(), !open);
        }
    }

    #[test]
    fn items_never_grow_out_of_the_glass() {
        let mut bar = Toolbar::new();
        for _ in 0..240 {
            bar.step(1.0 / 60.0);
            assert!(bar.slots.iter().all(|s| s.appear.value < 1.35));
        }
    }
}
