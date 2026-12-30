//! A window that we draw in: when to draw it, and what the mouse, a finger or a pen does to it.

use std::sync::Arc;
use std::time::Instant;

use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::window::Window;

use crate::gpu::Canvas;
use crate::shape::Vec2;

pub enum Pointer {
    /// In physical pixels within the window.
    Move(Vec2),
    Down,
    Up,
    Leave,
    /// The right button.
    Second,
}

pub struct Pane {
    pub window: Arc<Window>,
    pub canvas: Canvas,
    /// Something changed since the last frame.
    pub stale: bool,
    pub cursor: Vec2,
    last_frame: Option<Instant>,
    finger: Option<u64>,
}

impl Pane {
    pub fn new(window: Arc<Window>, canvas: Canvas) -> Self {
        window.request_redraw();
        Self { window, canvas, stale: true, cursor: [0.0; 2], last_frame: None, finger: None }
    }

    pub fn redraw(&mut self) {
        self.stale = true;
        self.window.request_redraw();
    }

    /// Seconds to advance animations by. The first frame after a pause must not jump.
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |t| (now - t).as_secs_f32().min(0.05));
        self.last_frame = Some(now);
        dt
    }

    pub fn finish(&mut self, animating: bool) {
        if animating {
            self.redraw();
        } else {
            self.last_frame = None;
        }
    }

    /// What a window event means for the pointer. Only the first finger counts.
    pub fn pointer(&mut self, event: &WindowEvent) -> Vec<Pointer> {
        let at = |p: PhysicalPosition<f64>| Pointer::Move([p.x as f32, p.y as f32]);
        match *event {
            WindowEvent::CursorMoved { position, .. } => vec![at(position)],
            WindowEvent::CursorLeft { .. } => vec![Pointer::Leave],
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                vec![if state == ElementState::Pressed { Pointer::Down } else { Pointer::Up }]
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Right, .. } => {
                vec![Pointer::Second]
            }
            WindowEvent::Touch(touch) if self.finger.is_none_or(|id| id == touch.id) => match touch.phase {
                TouchPhase::Started => {
                    self.finger = Some(touch.id);
                    vec![at(touch.location), Pointer::Down]
                }
                TouchPhase::Moved => vec![at(touch.location)],
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    self.finger = None;
                    vec![at(touch.location), Pointer::Up, Pointer::Leave]
                }
            },
            _ => Vec::new(),
        }
    }
}
