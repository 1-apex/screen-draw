//! A window that shows a blurred copy of what is behind it, within any outline.
//!
//! The simple ways to blur always fill the whole window, so this uses the compositor of Windows, the
//! documented way that also Microsoft's own apps get their blur.

use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBackdropBrush, CompositionRoundedRectangleGeometry, Compositor, ContainerVisual, InsetClip,
    SpriteVisual,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::core::{BOOL, Interface, Result};
use windows_numerics::{Vector2, Vector3};

use crate::shape::Shape;

pub struct Blur {
    root: ContainerVisual,
    clip: InsetClip,
    brush: CompositionBackdropBrush,
    pieces: Vec<(SpriteVisual, CompositionRoundedRectangleGeometry)>,
    compositor: Compositor,
    /// Dropping these ends the effect.
    _target: DesktopWindowTarget,
    _queue: DispatcherQueueController,
}

impl Blur {
    pub fn new(window: *mut core::ffi::c_void) -> Result<Self> {
        let window = HWND(window);
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let on = BOOL::from(true);
        // SAFETY: plain calls with valid arguments, on the thread that owns the window. `Blur` is dropped
        // on that thread as well.
        let (queue, compositor, target) = unsafe {
            let queue = CreateDispatcherQueueController(options)?;
            let size = size_of::<BOOL>() as u32;
            DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), size)?;
            let compositor = Compositor::new()?;
            let interop: ICompositorDesktopInterop = compositor.cast()?;
            let target = interop.CreateDesktopWindowTarget(window, false)?;
            (queue, compositor, target)
        };
        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let clip = compositor.CreateInsetClip()?;
        root.SetClip(&clip)?;
        target.SetRoot(&root)?;
        let brush = compositor.CreateHostBackdropBrush()?;
        Ok(Self { root, clip, brush, pieces: Vec::new(), compositor, _target: target, _queue: queue })
    }

    /// Blur only within these shapes, and nothing above `top`.
    pub fn shape(&mut self, shapes: &[Shape], top: f32) -> Result<()> {
        self.clip.SetTopInset(top)?;
        let boxes: Vec<_> = shapes.iter().flat_map(Shape::boxes).collect();
        while self.pieces.len() < boxes.len() {
            let (visual, outline) =
                (self.compositor.CreateSpriteVisual()?, self.compositor.CreateRoundedRectangleGeometry()?);
            visual.SetBrush(&self.brush)?;
            visual.SetAnchorPoint(Vector2 { X: 0.5, Y: 0.5 })?;
            visual.SetClip(&self.compositor.CreateGeometricClipWithGeometry(&outline)?)?;
            self.root.Children()?.InsertAtTop(&visual)?;
            self.pieces.push((visual, outline));
        }
        for (i, (visual, outline)) in self.pieces.iter().enumerate() {
            visual.SetIsVisible(i < boxes.len())?;
            let Some(b) = boxes.get(i) else { continue };
            let size = Vector2 { X: b.half[0] * 2.0, Y: b.half[1] * 2.0 };
            visual.SetSize(size)?;
            visual.SetOffset(Vector3 { X: b.center[0], Y: b.center[1], Z: 0.0 })?;
            visual.SetRotationAngle(b.angle)?;
            outline.SetSize(size)?;
            outline.SetCornerRadius(Vector2 { X: b.radius, Y: b.radius })?;
        }
        Ok(())
    }
}
