//! The map's one draw on the graphics card, into a surface the window shows.

use super::letters::{self, Letters};
use super::shapes::Instance;
use gpui::{WgpuSurfaceHandle, Window};

const SHADER: &str = include_str!("shader.wgsl");
const LABEL: Option<&str> = Some("orrery map");
/// The night sky behind the map, as red, green and blue.
const SKY: [f64; 3] = [0.031, 0.035, 0.051];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    viewport: [f32; 2],
    contrast: f32,
    pad: f32,
    gamma_ratios: [f32; 4],
}

fn shader_source() -> String {
    format!("{SHADER}\n{}", gpui::TEXT_COVERAGE_WGSL)
}

pub struct Renderer {
    pub surface: WgpuSurfaceHandle,
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    letters: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    room: usize,
}

impl Renderer {
    /// A surface `size` real pixels big. `None` while there is no graphics card.
    pub fn new(window: &mut Window, size: (u32, u32)) -> Option<Self> {
        // The window shows these bytes as they are, so colours are written as
        // they were chosen.
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let surface = window
            .create_wgpu_surface(size.0.max(1), size.1.max(1), format)
            .filter(|surface| !surface.is_device_lost())?;
        let device = surface.device();
        let layout = bind_layout(device);
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: LABEL,
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let letters = letters_texture(device);
        let letters_view = letters.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: LABEL,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&letters_view),
                },
            ],
        });
        let room = 8192;
        Some(Self {
            pipeline: pipeline(device, &layout, format),
            instances: instance_buffer(device, room),
            room,
            globals,
            letters,
            bind_group,
            surface,
        })
    }

    /// Draws `shapes` and hands the picture to the window. `false` when that
    /// could not be done now, because the surface is changing size.
    pub fn draw(&mut self, shapes: &[Instance], letters: &mut Letters) -> bool {
        // Held until the work is handed over: the window must find the card idle
        // to change the surface's size. Never waited for.
        let Some(_permission) = self.surface.try_submit_guard() else {
            return false;
        };
        let Some((view, size)) = self.surface.back_view_with_size() else {
            return false;
        };
        let device = self.surface.device().clone();
        let queue = self.surface.queue().clone();
        if shapes.len() > self.room {
            self.room = shapes.len().next_power_of_two();
            self.instances = instance_buffer(&device, self.room);
        }
        self.upload(&queue, shapes, letters, size);
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: LABEL });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: LABEL,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: SKY[0],
                            g: SKY[1],
                            b: SKY[2],
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..shapes.len() as u32);
        }
        queue.submit([encoder.finish()]);
        drop(view);
        self.surface.swap_buffers();
        true
    }

    fn upload(
        &self,
        queue: &wgpu::Queue,
        shapes: &[Instance],
        letters: &mut Letters,
        (width, height): (u32, u32),
    ) {
        for letter in letters.uploads.drain(..) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.letters,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: letter.texel.0,
                        y: letter.texel.1,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &letter.alpha,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(letter.size.0),
                    rows_per_image: Some(letter.size.1),
                },
                wgpu::Extent3d {
                    width: letter.size.0,
                    height: letter.size.1,
                    depth_or_array_layers: 1,
                },
            );
        }
        let correction = gpui::text_coverage_correction();
        let globals = Globals {
            viewport: [width as f32, height as f32],
            contrast: correction.enhanced_contrast,
            pad: 0.0,
            gamma_ratios: correction.gamma_ratios,
        };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(shapes));
    }
}

fn instance_buffer(device: &wgpu::Device, room: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: LABEL,
        size: (room * std::mem::size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn letters_texture(device: &wgpu::Device) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: LABEL,
        size: wgpu::Extent3d {
            width: letters::SIZE,
            height: letters::SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: LABEL,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: LABEL,
        source: wgpu::ShaderSource::Wgsl(shader_source().into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: LABEL,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: LABEL,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::shader_source;

    #[test]
    fn the_shader_is_valid() {
        let source = shader_source();
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("the shader is valid");
    }
}
