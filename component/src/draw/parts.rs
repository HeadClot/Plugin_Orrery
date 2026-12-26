//! What the passes of a jump share: each draws into a smaller picture first,
//! then lays that over the finished frame.

use helio_core::PassContext;

/// The pictures are drawn no taller than this, so that their cost does not grow
/// with the screen: at high, medium and low quality.
const HEIGHTS: [u32; 3] = [720, 600, 450];
/// Bright parts go above 1.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The size of the smaller picture for a frame of `width` by `height`, at a
/// quality of 1 (low) to 3 (high).
pub(super) fn picture_size(width: u32, height: u32, quality: u32) -> (u32, u32) {
    let small = height.clamp(1, HEIGHTS[3 - quality.clamp(1, 3) as usize]);
    let wide = u64::from(width) * u64::from(small) / u64::from(height.max(1));
    ((wide as u32).max(1), small)
}

/// Through Helio, so that a saved `.wgsl` file is drawn with while the editor
/// runs.
pub(super) fn shader(device: &wgpu::Device, source: &str) -> wgpu::ShaderModule {
    helio_core::shader::module(device, "Orrery Jump", source)
}

/// The smaller picture, made when first wanted and again when its size changes.
#[derive(Default)]
pub(super) struct Picture(Option<(wgpu::TextureView, (u32, u32))>);

impl Picture {
    pub(super) fn view(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        if let Some((view, made)) = &self.0 {
            if *made == size {
                return view.clone();
            }
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Orrery Jump"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        self.0 = Some((view.clone(), size));
        view
    }
}

/// The two pipelines of a pass and what they are bound to. Binding 0 is the
/// camera, 1 the pass's settings, 2 the scene's depth, 3 the smaller picture and
/// 4 its sampler. The picture is drawn with the first three.
pub(super) struct Kit {
    pub(super) uniforms: wgpu::Buffer,
    picture: (wgpu::RenderPipeline, wgpu::BindGroupLayout),
    over: (wgpu::RenderPipeline, wgpu::BindGroupLayout),
    sampler: wgpu::Sampler,
}

impl Kit {
    pub(super) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
        picture_entry: &str,
        uniform_bytes: u64,
    ) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let uniform = |binding| {
            entry(
                binding,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            )
        };
        let texture = |binding, sample_type| {
            entry(
                binding,
                wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )
        };
        let layout_of = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Orrery Jump"),
                entries,
            })
        };
        let picture_layout = layout_of(&[
            uniform(0),
            uniform(1),
            texture(2, wgpu::TextureSampleType::Depth),
        ]);
        let over_layout = layout_of(&[
            uniform(0),
            uniform(1),
            texture(2, wgpu::TextureSampleType::Depth),
            texture(3, wgpu::TextureSampleType::Float { filterable: true }),
            entry(
                4,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]);
        let pipeline = |layout: &wgpu::BindGroupLayout, entry: &str, format, blend| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Orrery Jump"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Orrery Jump"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let picture = pipeline(&picture_layout, picture_entry, FORMAT, None);
        let over = pipeline(
            &over_layout,
            "over_fs",
            format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        Self {
            uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Orrery Jump"),
                size: uniform_bytes,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            picture: (picture, picture_layout),
            over: (over, over_layout),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Orrery Jump"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    /// Draws `picture`, then lays it over the frame.
    pub(super) fn draw(
        &self,
        ctx: &mut PassContext,
        depth: &wgpu::TextureView,
        target: &wgpu::TextureView,
        picture: &wgpu::TextureView,
    ) {
        // Made each frame something shows: the depth is another view after a
        // resize, and a jump lasts seconds.
        let shared = || {
            [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ctx.camera.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ]
        };
        let first = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Orrery Jump"),
            layout: &self.picture.1,
            entries: &shared(),
        });
        let mut entries = shared().to_vec();
        entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::TextureView(picture),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        });
        let second = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Orrery Jump"),
            layout: &self.over.1,
            entries: &entries,
        });
        let steps = [
            (picture, &self.picture.0, &first),
            (target, &self.over.0, &second),
        ];
        for (view, pipeline, group) in steps {
            let colour = [Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })];
            let descriptor = wgpu::RenderPassDescriptor {
                label: Some("Orrery Jump"),
                color_attachments: &colour,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            };
            let mut pass = ctx.begin_render_pass(&descriptor);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
