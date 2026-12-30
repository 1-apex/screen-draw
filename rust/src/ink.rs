//! What is drawn on the screen: strokes, undo, erasing, ink that fades by itself, and the
//! animations of ink going away. Knows nothing about windows or the GPU.

use std::f32::consts::TAU;
use std::rc::Rc;

use crate::shape::{Color, Shape, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Fading,
    Highlighter,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Eraser,
}

pub const HIGHLIGHTER_ALPHA: f32 = 90.0 / 255.0;
pub const HIGHLIGHTER_SCALE: f32 = 4.0;
pub const ERASER_RADIUS: f32 = 10.0;

/// Fading ink: how long it stays, then how long it takes to go.
const FADE_AFTER: f32 = 1.6;
const FADE_FOR: f32 = 0.9;
const CLEAR_FOR: f32 = 0.55;
const SHRINK_FOR: f32 = 0.18;

impl Tool {
    /// Uses every mouse position. The other drawing tools only use the first and the last.
    pub fn is_freehand(self) -> bool {
        matches!(self, Tool::Pen | Tool::Fading | Tool::Highlighter)
    }
}

/// How to draw: chosen on the toolbar, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Brush {
    pub tool: Tool,
    pub color: Color,
    pub width: f32,
    /// Display scale, for sizes that don't depend on the chosen width.
    pub scale: f32,
}

fn mid(a: Vec2, b: Vec2) -> Vec2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn dist(a: Vec2, b: Vec2) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

struct Stroke {
    brush: Brush,
    /// Freehand: every point. Shapes: first and last.
    points: Vec<Vec2>,
    /// Freehand: the smoothed pieces no later point can change, so adding a point is O(1).
    /// Shapes: the whole shape.
    pieces: Vec<Shape>,
}

impl Stroke {
    fn new(brush: Brush, at: Vec2) -> Self {
        let points = if brush.tool.is_freehand() { vec![at] } else { vec![at, at] };
        Self { brush, points, pieces: Vec::new() }
    }

    fn move_to(&mut self, p: Vec2) {
        if self.points.last() == Some(&p) {
            return;
        }
        if !self.brush.tool.is_freehand() {
            self.points[1] = p;
            self.build_shape();
            return;
        }
        self.points.push(p);
        // Quadratic curves through the midpoints turn mouse samples into a smooth line.
        if let [.., a, b, c] = self.points[..] {
            let start = if self.points.len() == 3 { a } else { mid(a, b) };
            self.curve(start, b, mid(b, c));
        }
    }

    fn piece(&self, a: Vec2, b: Vec2) -> Shape {
        let Brush { tool, mut color, mut width, .. } = self.brush;
        if tool == Tool::Highlighter {
            color[3] *= HIGHLIGHTER_ALPHA;
            width *= HIGHLIGHTER_SCALE;
            return Shape::line(a, b, width, color).merged();
        }
        Shape::line(a, b, width, color)
    }

    fn curve(&mut self, a: Vec2, control: Vec2, b: Vec2) {
        let length = dist(a, control) + dist(control, b);
        let steps = (length / 4.0).ceil().clamp(1.0, 32.0);
        let mut from = a;
        for i in 1..=steps as u32 {
            let t = i as f32 / steps;
            let to: Vec2 = std::array::from_fn(|k| {
                (1.0 - t).powi(2) * a[k] + 2.0 * t * (1.0 - t) * control[k] + t * t * b[k]
            });
            self.pieces.push(self.piece(from, to));
            from = to;
        }
    }

    fn build_shape(&mut self) {
        let (a, b) = (self.points[0], self.points[1]);
        let outline = match self.brush.tool {
            Tool::Rect => vec![a, [b[0], a[1]], b, [a[0], b[1]], a],
            Tool::Ellipse => {
                let (c, rx, ry) = (mid(a, b), (b[0] - a[0]) / 2.0, (b[1] - a[1]) / 2.0);
                let steps = ((rx.abs() + ry.abs()) / 2.0).ceil().clamp(16.0, 240.0);
                (0..=steps as u32)
                    .map(|i| (i as f32 / steps * TAU).sin_cos())
                    .map(|(sin, cos)| [c[0] + rx * cos, c[1] + ry * sin])
                    .collect()
            }
            _ => vec![a, b],
        };
        self.pieces = outline.windows(2).map(|w| self.piece(w[0], w[1])).collect();
        if self.brush.tool == Tool::Arrow {
            let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
            let head = (12.0 * self.brush.scale).max(self.brush.width * 4.0);
            for side in [150f32, -150.0] {
                let (sin, cos) = (angle + side.to_radians()).sin_cos();
                self.pieces.push(self.piece(b, [b[0] + cos * head, b[1] + sin * head]));
            }
        }
    }

    /// The piece from the last settled point to the mouse; it changes with every new point.
    fn tail(&self) -> Option<Shape> {
        if !self.brush.tool.is_freehand() {
            return None;
        }
        let (a, b) = match self.points[..] {
            [.., a, b] if self.points.len() > 2 => (mid(a, b), b),
            [a, b] => (a, b),
            [a, ..] => (a, a), // a click leaves a dot
            [] => return None,
        };
        Some(self.piece(a, b))
    }

    fn shapes(&self) -> impl Iterator<Item = Shape> {
        self.pieces.iter().copied().chain(self.tail())
    }

    /// Would draw nothing: a shape clicked without dragging.
    fn is_empty(&self) -> bool {
        !self.brush.tool.is_freehand() && self.points[0] == self.points[1]
    }

    fn is_touched(&self, at: Vec2, radius: f32) -> bool {
        self.shapes().any(|s| s.distance(at) <= s.radius + radius)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Exit {
    /// Clear all: a wave from left to right lifts the ink off.
    Sweep,
    /// Erase and undo: the stroke thins out on the spot.
    Shrink,
}

struct Leaving {
    shapes: Vec<Shape>,
    exit: Exit,
    age: f32,
}

struct Fading {
    stroke: Stroke,
    age: f32,
}

#[derive(Default)]
pub struct Ink {
    strokes: Vec<Rc<Stroke>>,
    current: Option<Stroke>,
    /// The strokes before each change, so one undo reverts exactly one action.
    history: Vec<Vec<Rc<Stroke>>>,
    /// This eraser drag already has its undo step.
    erase_recorded: bool,
    erased_to: Vec2,
    fading: Vec<Fading>,
    leaving: Vec<Leaving>,
}

impl Ink {
    /// The button went down. With the eraser this starts erasing.
    pub fn begin(&mut self, brush: Brush, at: Vec2) {
        if brush.tool == Tool::Eraser {
            self.erase_recorded = false;
            self.erased_to = at;
            self.erase(at, ERASER_RADIUS * brush.scale);
        } else {
            self.current = Some(Stroke::new(brush, at));
        }
    }

    /// The mouse moved with the button down.
    pub fn extend(&mut self, brush: Brush, to: Vec2) {
        if let Some(stroke) = &mut self.current {
            stroke.move_to(to);
        } else if brush.tool == Tool::Eraser {
            // A quick flick must not jump over anything, so also erase between the mouse positions.
            let (from, radius) = (self.erased_to, ERASER_RADIUS * brush.scale);
            let steps = (dist(from, to) / radius).ceil().max(1.0);
            for i in 1..=steps as u32 {
                let t = i as f32 / steps;
                self.erase(std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t), radius);
            }
            self.erased_to = to;
        }
    }

    /// The button came up.
    pub fn finish(&mut self) {
        let Some(stroke) = self.current.take().filter(|s| !s.is_empty()) else { return };
        if stroke.brush.tool == Tool::Fading {
            self.fading.push(Fading { stroke, age: 0.0 });
        } else {
            self.history.push(self.strokes.clone());
            self.strokes.push(Rc::new(stroke));
        }
    }

    /// Drop the stroke being drawn.
    pub fn cancel(&mut self) {
        self.current = None;
    }

    fn erase(&mut self, at: Vec2, radius: f32) {
        let (hit, kept): (Vec<_>, Vec<_>) =
            self.strokes.iter().cloned().partition(|s| s.is_touched(at, radius));
        if hit.is_empty() {
            return;
        }
        if !self.erase_recorded {
            self.history.push(self.strokes.clone());
            self.erase_recorded = true;
        }
        self.strokes = kept;
        self.leave(&hit, Exit::Shrink);
    }

    pub fn undo(&mut self) {
        let Some(before) = self.history.pop() else { return };
        let now = std::mem::replace(&mut self.strokes, before);
        let gone: Vec<_> =
            now.into_iter().filter(|s| !self.strokes.iter().any(|kept| Rc::ptr_eq(kept, s))).collect();
        self.leave(&gone, Exit::Shrink);
    }

    /// Remove everything. Undo brings it back, except ink that was fading anyway.
    pub fn clear(&mut self) {
        self.current = None;
        let faded = self.fading.drain(..).flat_map(|f| fade(&f)).collect();
        self.leaving.push(Leaving { shapes: faded, exit: Exit::Sweep, age: 0.0 });
        if !self.strokes.is_empty() {
            let gone = std::mem::take(&mut self.strokes);
            self.leave(&gone, Exit::Sweep);
            self.history.push(gone);
        }
    }

    fn leave(&mut self, strokes: &[Rc<Stroke>], exit: Exit) {
        let shapes = strokes.iter().flat_map(|s| s.shapes()).collect();
        self.leaving.push(Leaving { shapes, exit, age: 0.0 });
    }

    /// Returns true while something is animating.
    pub fn step(&mut self, dt: f32) -> bool {
        self.fading.retain_mut(|f| {
            f.age += dt;
            f.age < FADE_AFTER + FADE_FOR
        });
        self.leaving.retain_mut(|l| {
            l.age += dt;
            !l.shapes.is_empty() && l.age < if l.exit == Exit::Sweep { CLEAR_FOR } else { SHRINK_FOR }
        });
        !(self.fading.is_empty() && self.leaving.is_empty())
    }

    pub fn emit(&self, out: &mut Vec<Shape>, screen_width: f32) {
        out.extend(self.strokes.iter().flat_map(|s| s.shapes()));
        for l in &self.leaving {
            out.extend(l.shapes.iter().map(|s| l.exit.apply(*s, l.age, screen_width)));
        }
        out.extend(self.fading.iter().flat_map(fade));
        out.extend(self.current.iter().flat_map(Stroke::shapes));
    }
}

impl Exit {
    fn apply(self, shape: Shape, age: f32, screen_width: f32) -> Shape {
        let mut s = shape.merged();
        if self == Exit::Shrink {
            let u = age / SHRINK_FOR;
            s.radius *= 1.0 - u;
            return s.fade(1.0 - u);
        }
        let phase = (s.geo[0] / screen_width.max(1.0)).clamp(0.0, 1.0);
        let u = ((age / CLEAR_FOR - phase * 0.45) / 0.55).clamp(0.0, 1.0);
        let lift = 70.0 * u * u;
        let sway = |y: f32| (y * 0.05 + u * 6.0).sin() * 14.0 * u;
        let [x1, y1, x2, y2] = s.geo;
        s.geo = [x1 + sway(y1), y1 - lift, x2 + sway(y2), y2 - lift];
        s.radius *= 1.0 - u;
        s.fade(1.0 - u)
    }
}

/// Fading ink goes in the order it was drawn, like a trail catching up with the pen.
fn fade(f: &Fading) -> Vec<Shape> {
    let mut shapes: Vec<Shape> = f.stroke.shapes().collect();
    let last = (shapes.len() - 1).max(1) as f32;
    for (i, s) in shapes.iter_mut().enumerate() {
        let t = (f.age - FADE_AFTER) / FADE_FOR;
        let u = ((t - i as f32 / last * 0.6) / 0.4).clamp(0.0, 1.0);
        if u > 0.0 {
            s.radius *= 1.0 - 0.7 * u;
            *s = s.merged().fade(1.0 - u);
        }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::rasterize;

    const RED: Color = [1.0, 0.0, 0.0, 1.0];

    fn brush(tool: Tool) -> Brush {
        Brush { tool, color: RED, width: 4.0, scale: 1.0 }
    }

    fn draw(ink: &mut Ink, tool: Tool, points: &[Vec2]) {
        ink.begin(brush(tool), points[0]);
        for &p in &points[1..] {
            ink.extend(brush(tool), p);
        }
        ink.finish();
    }

    fn settle(ink: &mut Ink) {
        for _ in 0..100 {
            ink.step(0.05);
        }
    }

    fn emitted(ink: &Ink) -> Vec<Shape> {
        let mut out = Vec::new();
        ink.emit(&mut out, 200.0);
        out
    }

    /// Opacity (0-255) at a point of a 200x200 picture of the ink.
    fn alpha(ink: &Ink, x: usize, y: usize) -> u8 {
        rasterize(&emitted(ink), 200, 200)[(y * 200 + x) * 4 + 3]
    }

    #[test]
    fn a_click_leaves_a_dot_with_a_pen_and_nothing_with_a_shape() {
        for tool in [Tool::Pen, Tool::Highlighter, Tool::Line, Tool::Arrow, Tool::Rect, Tool::Ellipse] {
            let mut ink = Ink::default();
            draw(&mut ink, tool, &[[50.0, 50.0]]);
            assert_eq!(alpha(&ink, 50, 50) > 0, tool.is_freehand(), "{tool:?}");
            assert_eq!(ink.history.len(), usize::from(tool.is_freehand()), "{tool:?} undo steps");
        }
    }

    #[test]
    fn each_tool_paints_where_it_should() {
        use Tool::*;
        // From (40,60) to (160,140): tool, painted points, empty points.
        type Points = &'static [(usize, usize)];
        let cases: [(Tool, Points, Points); 4] = [
            (Line, &[(41, 60), (100, 100), (159, 139)], &[(40, 140), (100, 60)]),
            (Arrow, &[(41, 60), (100, 100), (148, 139), (154, 128)], &[(40, 140)]),
            (Rect, &[(100, 60), (40, 100), (160, 100), (100, 140)], &[(100, 100)]),
            (Ellipse, &[(100, 60), (40, 100), (160, 100), (100, 140)], &[(100, 100), (41, 61)]),
        ];
        for (tool, painted, empty) in cases {
            for ends in [[[40.0, 60.0], [160.0, 140.0]], [[160.0, 140.0], [40.0, 60.0]]] {
                if tool == Arrow && ends[0][0] > 100.0 {
                    continue; // an arrow the other way round is a different picture
                }
                let mut ink = Ink::default();
                draw(&mut ink, tool, &[ends[0], [90.0, 20.0], ends[1]]);
                for &(x, y) in painted {
                    assert!(alpha(&ink, x, y) > 100, "{tool:?} at {x},{y}");
                }
                for &(x, y) in empty {
                    assert_eq!(alpha(&ink, x, y), 0, "{tool:?} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn a_stroke_is_unbroken_from_first_to_last_point() {
        let points: Vec<Vec2> = (0..40).map(|i| [i as f32 * 9.0, (i as f32).sin() * 50.0]).collect();
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Pen, &points);
        let shapes = emitted(&ink);
        assert_eq!(shapes[0].geo[..2], points[0]);
        assert_eq!(shapes.last().unwrap().geo[2..], points[39]);
        for pair in shapes.windows(2) {
            assert!(dist([pair[0].geo[2], pair[0].geo[3]], [pair[1].geo[0], pair[1].geo[1]]) < 0.01);
        }
    }

    #[test]
    fn a_highlighter_crossing_itself_does_not_get_darker() {
        let mut ink = Ink::default();
        let there_and_back = [[40.0, 100.0], [100.0, 100.0], [160.0, 100.0], [100.0, 100.0], [40.0, 100.0]];
        draw(&mut ink, Tool::Highlighter, &there_and_back);
        for x in [45, 80, 100, 130] {
            assert_eq!(alpha(&ink, x, 100), 90, "at {x}");
        }
        assert!(alpha(&ink, 100, 107) > 0, "four times the pen width");
    }

    #[test]
    fn undo_reverts_one_action_at_a_time() {
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Line, &[[0.0, 0.0], [50.0, 0.0]]);
        draw(&mut ink, Tool::Line, &[[0.0, 90.0], [50.0, 90.0]]);
        ink.clear();
        assert_eq!(ink.strokes.len(), 0);
        for expected in [2, 1, 0, 0] {
            ink.undo();
            assert_eq!(ink.strokes.len(), expected);
        }
    }

    #[test]
    fn clearing_nothing_takes_no_undo_step() {
        let mut ink = Ink::default();
        ink.clear();
        assert!(ink.history.is_empty());
        assert!(!ink.step(0.01), "and animates nothing");
    }

    #[test]
    fn an_eraser_drag_removes_what_it_touches_as_one_undo_step() {
        let mut ink = Ink::default();
        for y in [20.0, 60.0, 150.0] {
            draw(&mut ink, Tool::Line, &[[0.0, y], [100.0, y]]);
        }
        draw(&mut ink, Tool::Eraser, &[[50.0, 0.0], [50.0, 30.0], [50.0, 50.0], [50.0, 90.0]]);
        assert_eq!(ink.strokes.len(), 1);
        ink.undo();
        assert_eq!(ink.strokes.len(), 3);
    }

    #[test]
    fn a_quick_eraser_flick_does_not_jump_over_strokes() {
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Line, &[[0.0, 100.0], [100.0, 100.0]]);
        draw(&mut ink, Tool::Eraser, &[[50.0, 0.0], [50.0, 200.0]]);
        assert!(ink.strokes.is_empty());
    }

    #[test]
    fn the_eraser_reaches_its_radius_plus_half_the_stroke() {
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Line, &[[0.0, 50.0], [100.0, 50.0]]);
        draw(&mut ink, Tool::Eraser, &[[50.0, 62.5]]);
        assert_eq!(ink.strokes.len(), 1);
        draw(&mut ink, Tool::Eraser, &[[50.0, 61.5]]);
        assert_eq!(ink.strokes.len(), 0);
    }

    #[test]
    fn the_inside_of_a_rectangle_is_not_erased() {
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Rect, &[[0.0, 0.0], [100.0, 100.0]]);
        draw(&mut ink, Tool::Eraser, &[[50.0, 50.0]]);
        assert_eq!(ink.strokes.len(), 1);
    }

    #[test]
    fn fading_ink_stays_then_goes_and_never_enters_undo() {
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Fading, &[[20.0, 100.0], [100.0, 100.0], [180.0, 100.0]]);
        assert!(ink.step(FADE_AFTER - 0.05));
        assert_eq!((alpha(&ink, 25, 100), alpha(&ink, 175, 100)), (255, 255));
        ink.step(FADE_FOR * 0.5);
        assert!(alpha(&ink, 25, 100) < alpha(&ink, 175, 100), "goes in the order it was drawn");
        assert!(!ink.step(FADE_FOR));
        assert!(emitted(&ink).is_empty());
        assert!(ink.history.is_empty());
    }

    #[test]
    fn removed_ink_animates_out_and_leaves_nothing() {
        for remove in [Ink::clear, Ink::undo] {
            let mut ink = Ink::default();
            draw(&mut ink, Tool::Pen, &[[10.0, 100.0], [150.0, 100.0]]);
            remove(&mut ink);
            assert!(ink.step(0.05));
            assert!(!emitted(&ink).is_empty());
            settle(&mut ink);
            assert!(emitted(&ink).is_empty());
        }
    }

    #[test]
    fn a_cancelled_stroke_leaves_no_trace() {
        let mut ink = Ink::default();
        ink.begin(brush(Tool::Pen), [0.0, 0.0]);
        ink.cancel();
        ink.extend(brush(Tool::Pen), [50.0, 50.0]);
        ink.finish();
        assert!(emitted(&ink).is_empty() && ink.history.is_empty());
    }
}
