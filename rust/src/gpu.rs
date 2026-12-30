//! Draws a list of shapes into a transparent window.

use std::sync::Arc;

use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::shape::Shape;

pub struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Indexed by `Shape::is_merged`.
    pipelines: [wgpu::RenderPipeline; 2],
    bind_layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}

pub struct Canvas {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    viewport: wgpu::Buffer,
    bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
}

impl Gpu {
    /// Also returns the canvas for `window`, because the adapter is chosen to suit it.
    pub fn new(window: Arc<Window>) -> Result<(Self, Canvas), String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::DX12 | wgpu::Backends::METAL;
        // The only DX12 path that can be transparent: a swapchain on a DirectComposition visual.
        desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(desc);
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| format!("no usable graphics adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;

        // Not an sRGB format: colors then blend the way they do in the Python app.
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let module = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let stronger_wins = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let merged = wgpu::BlendState { color: stronger_wins, alpha: stronger_wins };
        let pipelines = [wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING, merged].map(|blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shapes"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Shape>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let gpu = Self { instance, adapter, device, queue, pipelines, bind_layout, format };
        let canvas = gpu.canvas_on(surface, &window)?;
        Ok((gpu, canvas))
    }

    pub fn canvas(&self, window: Arc<Window>) -> Result<Canvas, String> {
        let surface = self.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        self.canvas_on(surface, &window)
    }

    fn canvas_on(&self, surface: wgpu::Surface<'static>, window: &Window) -> Result<Canvas, String> {
        let size = window.inner_size();
        let caps = surface.get_capabilities(&self.adapter);
        let mut config = surface
            .get_default_config(&self.adapter, size.width.max(1), size.height.max(1))
            .ok_or("the graphics adapter cannot draw to this window")?;
        config.format = self.format;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1; // the pen must not trail the mouse
        // An opaque overlay would hide the whole desktop, so refuse to run rather than do that.
        config.alpha_mode = [
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::PostMultiplied, // what Metal calls its (premultiplied) mode
        ]
        .into_iter()
        .find(|m| caps.alpha_modes.contains(m))
        .ok_or_else(|| format!("no transparent window support, only {:?}", caps.alpha_modes))?;
        surface.configure(&self.device, &config);

        let viewport = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&[size.width as f32, size.height as f32, 0.0, 0.0]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bind_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: viewport.as_entire_binding() }],
        });
        let instances = self.instance_buffer(256);
        Ok(Canvas { surface, config, viewport, bind, instances })
    }

    fn instance_buffer(&self, shapes: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (shapes * size_of::<Shape>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn resize(&self, canvas: &mut Canvas, width: u32, height: u32) {
        if width == 0 || height == 0 || (canvas.config.width, canvas.config.height) == (width, height) {
            return;
        }
        (canvas.config.width, canvas.config.height) = (width, height);
        canvas.surface.configure(&self.device, &canvas.config);
        let size = [width as f32, height as f32, 0.0, 0.0];
        self.queue.write_buffer(&canvas.viewport, 0, bytemuck::bytes_of(&size));
    }

    /// Returns false if nothing was shown and the frame should be tried again.
    pub fn draw(&self, canvas: &mut Canvas, shapes: &[Shape]) -> bool {
        use wgpu::CurrentSurfaceTexture as Frame;
        let frame = match canvas.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => frame,
            Frame::Outdated | Frame::Lost => {
                canvas.surface.configure(&self.device, &canvas.config);
                return false;
            }
            Frame::Timeout => return false,
            Frame::Occluded | Frame::Validation => return true,
        };
        if canvas.instances.size() < size_of_val(shapes) as u64 {
            canvas.instances = self.instance_buffer(shapes.len().next_power_of_two());
        }
        self.queue.write_buffer(&canvas.instances, 0, bytemuck::cast_slice(shapes));
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &canvas.bind, &[]);
            pass.set_vertex_buffer(0, canvas.instances.slice(..));
            let mut first = 0;
            for run in shapes.chunk_by(|a, b| a.is_merged() == b.is_merged()) {
                let next = first + run.len() as u32;
                pass.set_pipeline(&self.pipelines[usize::from(run[0].is_merged())]);
                pass.draw(0..4, first..next);
                first = next;
            }
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        true
    }

    pub fn describe(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_compiles() {
        if let Err(e) = wgpu::naga::front::wgsl::parse_str(include_str!("shader.wgsl")) {
            panic!("{}", e.emit_to_string(include_str!("shader.wgsl")));
        }
    }
}
