//! What is drawn on the screen: strokes, undo, erasing, ink that fades by itself, and the
//! animations of ink going away. Knows nothing about windows or the GPU.

use std::f32::consts::TAU;
use std::rc::Rc;

use crate::font::Font;
use crate::shape::{Blend, Color, Shape, Vec2, white};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlighter,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Laser,
    Text,
    /// Removes whole strokes.
    Eraser,
    /// Removes what is under it, like a real one.
    PixelEraser,
}

pub const HIGHLIGHTER_ALPHA: f32 = 90.0 / 255.0;
pub const HIGHLIGHTER_SCALE: f32 = 4.0;
pub const ERASER_RADIUS: f32 = 10.0;

/// Fading ink: how long it stays, then how long it takes to go.
const FADE_AFTER: f32 = 1.6;
const FADE_FOR: f32 = 0.9;
/// How long the trail of the laser pointer is, in seconds.
const LASER_FOR: f32 = 0.6;
const CLEAR_FOR: f32 = 0.55;
const SHRINK_FOR: f32 = 0.18;

impl Tool {
    /// Uses every mouse position. The other drawing tools only use the first and the last.
    pub fn is_freehand(self) -> bool {
        matches!(self, Tool::Pen | Tool::Highlighter | Tool::PixelEraser)
    }
}

/// How to draw: chosen on the toolbar, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Brush {
    pub tool: Tool,
    /// See-through colors are fine.
    pub color: Color,
    pub width: f32,
    /// Display scale, for sizes that don't depend on the chosen width.
    pub scale: f32,
    /// Freehand ink that goes away by itself.
    pub fades: bool,
}

impl Brush {
    pub fn letter_size(&self) -> u32 {
        (14.0 * self.scale + 2.6 * self.width).round() as u32
    }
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
    /// Shapes: the whole shape. Text: the letters.
    pieces: Vec<Shape>,
    text: String,
    /// Text: where the next letter goes, from top to bottom.
    caret: [Vec2; 2],
}

impl Stroke {
    fn new(brush: Brush, at: Vec2) -> Self {
        let points = if brush.tool.is_freehand() { vec![at] } else { vec![at, at] };
        let caret = [at, [at[0], at[1] + brush.letter_size() as f32]];
        Self { brush, points, pieces: Vec::new(), text: String::new(), caret }
    }

    fn set_text(&mut self, text: String, font: &mut Font) {
        self.text = text;
        self.pieces.clear();
        let size = self.brush.letter_size();
        let ([baseline, next], start) = (font.line(size), self.points[0]);
        let mut pen = start;
        for letter in self.text.chars() {
            if letter == '\n' {
                pen = [start[0], pen[1] + next];
                continue;
            }
            let glyph = font.glyph(letter, size);
            let [_, _, w, h] = glyph.place;
            if w > 0.0 {
                // On whole pixels, or the letters get blurry.
                let x = (pen[0] + glyph.offset[0]).round() + w / 2.0;
                let y = (pen[1] + baseline + glyph.offset[1]).round() + h / 2.0;
                self.pieces.push(Shape::glyph([x, y], [w / 2.0, h / 2.0], glyph.place, self.brush.color));
            }
            pen[0] += glyph.advance;
        }
        self.caret = [pen, [pen[0], pen[1] + size as f32]];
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
        }
        if tool == Tool::PixelEraser {
            let width = 2.0 * ERASER_RADIUS * self.brush.scale;
            return Shape::line(a, b, width, white(1.0)).blend(Blend::Erase);
        }
        let line = Shape::line(a, b, width, color);
        if color[3] < 1.0 { line.blend(Blend::Merged) } else { line }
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

    /// Would draw nothing: a shape clicked without dragging, or no text.
    fn is_empty(&self) -> bool {
        if self.brush.tool == Tool::Text {
            return self.pieces.is_empty();
        }
        !self.brush.tool.is_freehand() && self.points[0] == self.points[1]
    }

    fn is_touched(&self, at: Vec2, radius: f32) -> bool {
        self.shapes().any(|s| s.distance(at) <= radius)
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
    /// The trail of the laser pointer: where, how long ago.
    laser: Vec<(Vec2, f32)>,
    laser_on: bool,
    laser_brush: Option<Brush>,
}

impl Ink {
    /// The button went down. With the eraser this starts erasing.
    pub fn begin(&mut self, brush: Brush, at: Vec2) {
        match brush.tool {
            Tool::Eraser => {
                self.erase_recorded = false;
                self.erased_to = at;
                self.erase(at, ERASER_RADIUS * brush.scale);
            }
            Tool::Laser => {
                self.laser = vec![(at, 0.0)];
                self.laser_on = true;
                self.laser_brush = Some(brush);
            }
            _ => self.current = Some(Stroke::new(brush, at)),
        }
    }

    /// The mouse moved with the button down.
    pub fn extend(&mut self, brush: Brush, to: Vec2) {
        if let Some(stroke) = &mut self.current {
            stroke.move_to(to);
        } else if self.laser_on {
            self.laser.push((to, 0.0));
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

    pub fn is_typing(&self) -> bool {
        self.current.as_ref().is_some_and(|s| s.brush.tool == Tool::Text)
    }

    /// Change the text being typed.
    pub fn edit(&mut self, font: &mut Font, change: impl FnOnce(&mut String)) {
        if let Some(stroke) = self.current.as_mut().filter(|s| s.brush.tool == Tool::Text) {
            let mut text = std::mem::take(&mut stroke.text);
            change(&mut text);
            stroke.set_text(text, font);
        }
    }

    /// How many actions can be undone.
    pub fn actions(&self) -> usize {
        self.history.len()
    }

    /// The button came up, or the text is complete.
    pub fn finish(&mut self) {
        self.laser_on = false;
        let Some(stroke) = self.current.take().filter(|s| !s.is_empty()) else { return };
        if stroke.brush.fades && stroke.brush.tool != Tool::PixelEraser && stroke.brush.tool.is_freehand() {
            self.fading.push(Fading { stroke, age: 0.0 });
        } else {
            self.history.push(self.strokes.clone());
            self.strokes.push(Rc::new(stroke));
        }
    }

    /// Drop the stroke being drawn.
    pub fn cancel(&mut self) {
        self.current = None;
        self.laser_on = false;
    }

    fn erase(&mut self, at: Vec2, radius: f32) {
        // Nothing is left to touch where the other eraser has been since.
        let rubbed = |s: &Rc<Stroke>| s.brush.tool == Tool::PixelEraser;
        let last_rub = self.strokes.iter().rposition(|s| rubbed(s) && s.is_touched(at, 0.0));
        let mut index = 0..;
        let (hit, kept): (Vec<_>, Vec<_>) = self.strokes.iter().cloned().partition(|s| {
            let gone = index.next() < last_rub;
            !rubbed(s) && !gone && s.is_touched(at, radius)
        });
        if hit.is_empty() {
            return;
        }
        self.leave(&hit, Exit::Shrink);
        if !self.erase_recorded {
            self.history.push(self.strokes.clone());
            self.erase_recorded = true;
        }
        self.strokes = kept;
    }

    pub fn undo(&mut self) {
        if self.current.take().is_some() {
            return;
        }
        let Some(before) = self.history.pop() else { return };
        let is_in = |all: &[Rc<Stroke>], s| all.iter().any(|kept| Rc::ptr_eq(kept, s));
        let gone: Vec<_> = self.strokes.iter().filter(|s| !is_in(&before, s)).cloned().collect();
        self.leave(&gone, Exit::Shrink);
        self.strokes = before;
    }

    /// Remove everything. Undo brings it back, except ink that was fading anyway.
    pub fn clear(&mut self) {
        self.current = None;
        let faded = self.fading.drain(..).flat_map(|f| fade(&f)).collect();
        self.leaving.push(Leaving { shapes: faded, exit: Exit::Sweep, age: 0.0 });
        if !self.strokes.is_empty() {
            let gone = self.strokes.clone();
            self.leave(&gone, Exit::Sweep);
            self.history.push(std::mem::take(&mut self.strokes));
        }
    }

    /// Animate strokes out. They must still be in `strokes`, to know what has been rubbed out of them.
    fn leave(&mut self, gone: &[Rc<Stroke>], exit: Exit) {
        let mut shapes = Vec::new();
        for (i, stroke) in self.strokes.iter().enumerate() {
            if stroke.brush.tool == Tool::PixelEraser || !gone.iter().any(|g| Rc::ptr_eq(g, stroke)) {
                continue;
            }
            let rubs: Vec<Shape> = self.strokes[i..]
                .iter()
                .filter(|s| s.brush.tool == Tool::PixelEraser)
                .flat_map(|s| s.shapes())
                .collect();
            if rubs.is_empty() {
                shapes.extend(stroke.shapes());
                continue;
            }
            for piece in stroke.shapes().flat_map(chop) {
                let [x, y, z, w] = piece.geo;
                let middle = if piece.is_box() { [x, y] } else { mid([x, y], [z, w]) };
                if !rubs.iter().any(|r| r.distance(middle) <= 0.0) {
                    shapes.push(piece);
                }
            }
        }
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
        for point in &mut self.laser {
            point.1 += dt;
        }
        let head = self.laser.last().copied();
        self.laser.retain(|p| p.1 < LASER_FOR);
        if let Some((at, _)) = head.filter(|_| self.laser_on) {
            // The dot itself stays for as long as the button is down.
            if self.laser.last().is_none_or(|p| p.0 != at) {
                self.laser.push((at, 0.0));
            } else if let Some(last) = self.laser.last_mut() {
                last.1 = 0.0;
            }
        }
        let laser = if self.laser_on { self.laser.len() > 1 } else { !self.laser.is_empty() };
        laser || !(self.fading.is_empty() && self.leaving.is_empty())
    }

    pub fn emit(&self, out: &mut Vec<Shape>, screen_width: f32) {
        let rubbing = self.current.as_ref().filter(|s| s.brush.tool == Tool::PixelEraser);
        out.extend(self.strokes.iter().flat_map(|s| s.shapes()));
        out.extend(rubbing.into_iter().flat_map(Stroke::shapes));
        for l in &self.leaving {
            out.extend(l.shapes.iter().map(|s| l.exit.apply(*s, l.age, screen_width)));
        }
        out.extend(self.fading.iter().flat_map(fade));
        if rubbing.is_none() {
            out.extend(self.current.iter().flat_map(Stroke::shapes));
        }
        if let Some(stroke) = self.current.as_ref().filter(|_| self.is_typing()) {
            let [top, bottom] = stroke.caret;
            out.push(Shape::line(top, bottom, 2.0 * stroke.brush.scale, stroke.brush.color));
        }
        self.emit_laser(out);
    }

    fn emit_laser(&self, out: &mut Vec<Shape>) {
        let Some(brush) = &self.laser_brush else { return };
        let width = 5.0 * brush.scale + brush.width * 0.5;
        let glow =
            |a, b, width, color, alpha: f32| Shape::line(a, b, width, color).fade(alpha).blend(Blend::Merged);
        for pair in self.laser.windows(2) {
            let u = 1.0 - pair[1].1 / LASER_FOR;
            let (a, b) = (pair[0].0, pair[1].0);
            out.push(glow(a, b, width * u, brush.color, 0.45 * u).soft(4.0 * width));
            out.push(glow(a, b, width * u, brush.color, u));
        }
        if let Some(&(at, _)) = self.laser.last().filter(|_| self.laser_on) {
            out.push(glow(at, at, width * 1.6, brush.color, 0.7).soft(5.0 * width));
            out.push(Shape::dot(at, width * 0.8, brush.color));
            out.push(Shape::dot(at, width * 0.4, white(0.9)));
        }
    }
}

/// Cut a long line into short ones.
fn chop(piece: Shape) -> Vec<Shape> {
    let [x, y, z, w] = piece.geo;
    let parts = if piece.is_box() { 1.0 } else { (dist([x, y], [z, w]) / 6.0).ceil().max(1.0) };
    if parts == 1.0 {
        return vec![piece];
    }
    let at = |t: f32| [x + (z - x) * t / parts, y + (w - y) * t / parts];
    (0..parts as u32)
        .map(|i| {
            let ([ax, ay], [bx, by]) = (at(i as f32), at(i as f32 + 1.0));
            let mut part = piece;
            part.geo = [ax, ay, bx, by];
            part
        })
        .collect()
}

impl Exit {
    fn apply(self, shape: Shape, age: f32, screen_width: f32) -> Shape {
        let mut s = shape.blend(Blend::Merged);
        if self == Exit::Shrink {
            let u = age / SHRINK_FOR;
            if s.is_box() {
                return s.fade(1.0 - u);
            }
            s.radius *= 1.0 - u;
            return s.fade(1.0 - u);
        }
        let phase = (s.geo[0] / screen_width.max(1.0)).clamp(0.0, 1.0);
        let u = ((age / CLEAR_FOR - phase * 0.45) / 0.55).clamp(0.0, 1.0);
        let lift = 70.0 * u * u;
        let sway = |y: f32| (y * 0.05 + u * 6.0).sin() * 14.0 * u;
        let [x1, y1, x2, y2] = s.geo;
        if s.is_box() {
            s.geo = [x1 + sway(y1), y1 - lift, x2, y2];
            return s.fade(1.0 - u);
        }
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
            *s = s.blend(Blend::Merged).fade(1.0 - u);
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
        Brush { tool, color: RED, width: 4.0, scale: 1.0, fades: false }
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
        let fading = Brush { fades: true, ..brush(Tool::Pen) };
        ink.begin(fading, [20.0, 100.0]);
        ink.extend(fading, [100.0, 100.0]);
        ink.extend(fading, [180.0, 100.0]);
        ink.finish();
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
    fn the_pixel_eraser_removes_what_is_under_it_and_undo_restores_it() {
        let mut ink = Ink::default();
        draw(&mut ink, Tool::Line, &[[0.0, 100.0], [200.0, 100.0]]);
        draw(&mut ink, Tool::PixelEraser, &[[100.0, 60.0], [100.0, 140.0]]);
        draw(&mut ink, Tool::Line, &[[0.0, 120.0], [200.0, 120.0]]);
        assert_eq!([50, 100, 150].map(|x| alpha(&ink, x, 100)), [255, 0, 255]);
        assert_eq!(alpha(&ink, 100, 120), 255, "later ink is not affected");

        // The other eraser finds nothing in the gap, and does not count the rubbing as a stroke.
        draw(&mut ink, Tool::Eraser, &[[100.0, 85.0]]);
        assert_eq!(ink.strokes.len(), 3);

        ink.clear();
        ink.step(0.001);
        assert_eq!(alpha(&ink, 100, 100), 0, "the gap stays a gap while the ink leaves");
        assert!(alpha(&ink, 180, 100) > 0);
        ink.undo();
        ink.undo();
        ink.undo();
        settle(&mut ink);
        assert_eq!(alpha(&ink, 100, 100), 255);
    }

    #[test]
    fn see_through_ink_crossing_itself_does_not_get_darker() {
        let half = Brush { color: [1.0, 0.0, 0.0, 0.5], ..brush(Tool::Pen) };
        let mut ink = Ink::default();
        ink.begin(half, [40.0, 100.0]);
        for x in [100.0, 160.0, 100.0, 40.0] {
            ink.extend(half, [x, 100.0]);
        }
        ink.finish();
        assert_eq!([45, 80, 100].map(|x| alpha(&ink, x, 100)), [128; 3]);
    }

    #[test]
    fn typing_makes_one_undoable_stroke_that_can_be_erased() {
        let (mut ink, mut font) = (Ink::default(), Font::default());
        ink.begin(brush(Tool::Text), [20.0, 20.0]);
        assert!(ink.is_typing());
        ink.edit(&mut font, |t| t.push_str("Hi"));
        let first_line = ink.current.as_ref().unwrap().caret[0];
        ink.edit(&mut font, |t| t.push_str("\nyoux"));
        ink.edit(&mut font, |t| t.truncate(6));
        let stroke = ink.current.as_ref().unwrap();
        assert_eq!((stroke.text.as_str(), stroke.pieces.len()), ("Hi\nyou", 5));
        assert!(stroke.caret[0][1] > first_line[1]);
        ink.finish();
        assert!(!ink.is_typing());
        assert_eq!(ink.actions(), 1);
        draw(&mut ink, Tool::Eraser, &[[25.0, 35.0]]);
        assert!(ink.strokes.is_empty());

        ink.begin(brush(Tool::Text), [20.0, 20.0]);
        ink.edit(&mut font, |t| t.push(' '));
        ink.finish();
        assert_eq!(ink.actions(), 2, "blank text leaves nothing");
    }

    #[test]
    fn the_laser_leaves_no_ink_and_rests_while_held_still() {
        let mut ink = Ink::default();
        ink.begin(brush(Tool::Laser), [10.0, 10.0]);
        ink.extend(brush(Tool::Laser), [90.0, 90.0]);
        assert!(ink.step(0.1), "the trail is moving");
        ink.step(LASER_FOR);
        assert!(!ink.step(0.1), "only the dot is left, so nothing needs to be drawn again");
        assert!(alpha(&ink, 90, 90) > 200);
        ink.finish();
        settle(&mut ink);
        assert!(emitted(&ink).is_empty() && ink.actions() == 0);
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
