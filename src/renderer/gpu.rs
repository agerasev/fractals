use crate::{
    palette::MAX_STOPS,
    progressive::{Grid, Job, PATCH_SIDE, Rect},
    settings::{MAX_ITERATIONS, Settings},
    view::View,
};
use wgame::gfx::{Graphics, Target};

use super::orbit::TEXTURE_WIDTH;

const ROWS: usize = 9 + MAX_STOPS;

pub struct Image {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

impl Image {
    fn new(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fractal image"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view }
    }
}

pub struct Images {
    pub size: [u32; 2],
    pub levels: [Image; 2],
    display: Image,
    bindings: [wgpu::BindGroup; 2],
    display_binding: wgpu::BindGroup,
}

pub struct Gpu {
    pub graphics: Graphics,
    pub images: Option<Images>,
    scratch: Image,
    reference: Image,
    reference_count: u32,
    pub perturbation: bool,
    layout: wgpu::BindGroupLayout,
    present_layout: wgpu::BindGroupLayout,
    parameters: wgpu::Buffer,
    viewport: wgpu::Buffer,
    sample: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
    present: wgpu::RenderPipeline,
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(bytes: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(bytes),
        },
        count: None,
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(entry),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Gpu {
    pub fn new(graphics: &Graphics) -> Self {
        let device = graphics.device();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fractal sampling"),
            entries: &[
                uniform_entry((ROWS * 16) as u64),
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
            ],
        });
        let present_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fractal presentation"),
            entries: &[uniform_entry(16), texture_entry(1)],
        });
        let buffer = |size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("fractal parameters"),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fractal sampling"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "const MAX_STOPS: u32 = {MAX_STOPS}u;\nconst REFERENCE_WIDTH: u32 = {TEXTURE_WIDTH}u;\n{}\n{}",
                    include_str!("../mandelbrot.wgsl"),
                    include_str!("../perturbation.wgsl")
                )
                .into(),
            ),
        });
        let present_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fractal presentation"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../present.wgsl").into()),
        });
        Self {
            sample: pipeline(
                device,
                &layout,
                &shader,
                "sample_main",
                wgpu::TextureFormat::Rgba32Float,
            ),
            resolve: pipeline(
                device,
                &layout,
                &shader,
                "resolve_main",
                wgpu::TextureFormat::Rgba8Unorm,
            ),
            present: pipeline(
                device,
                &present_layout,
                &present_shader,
                "fragment_main",
                graphics.format(),
            ),
            parameters: buffer((ROWS * 16) as u64),
            viewport: buffer(16),
            scratch: Image::new(device, [PATCH_SIDE; 2], wgpu::TextureFormat::Rgba32Float),
            reference: Image::new(
                device,
                [TEXTURE_WIDTH, (MAX_ITERATIONS + 1).div_ceil(TEXTURE_WIDTH)],
                wgpu::TextureFormat::Rgba32Float,
            ),
            reference_count: 0,
            perturbation: false,
            layout,
            present_layout,
            images: None,
            graphics: graphics.clone(),
        }
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        if self
            .images
            .as_ref()
            .is_some_and(|images| images.size == size)
        {
            return;
        }
        let device = self.graphics.device();
        let levels =
            std::array::from_fn(|_| Image::new(device, size, wgpu::TextureFormat::Rgba32Float));
        let bindings = std::array::from_fn(|index| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fractal levels"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.parameters.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&levels[1 - index].view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&levels[index].view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.reference.view),
                    },
                ],
            })
        });
        let display = Image::new(device, size, wgpu::TextureFormat::Rgba8Unorm);
        let display_binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fractal display"),
            layout: &self.present_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.viewport.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&display.view),
                },
            ],
        });
        self.images = Some(Images {
            size,
            levels,
            display,
            bindings,
            display_binding,
        });
    }

    pub fn upload_reference(&mut self, samples: &[fractals::reference::Sample]) {
        assert!(samples.len() >= 2 && samples.len() <= MAX_ITERATIONS as usize + 1);
        let width = TEXTURE_WIDTH;
        let height = (samples.len() as u32).div_ceil(width);
        let mut pixels = vec![[0.0_f32; 4]; (width * height) as usize];
        for (dst, sample) in pixels.iter_mut().zip(samples) {
            *dst = super::orbit::encode(*sample);
        }
        self.graphics.queue().write_texture(
            self.reference.texture.as_image_copy(),
            bytemuck::cast_slice(&pixels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 16),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.reference_count = samples.len() as u32;
    }

    pub fn submit(&self, work: Work<'_>) -> wgpu::SubmissionIndex {
        let Work {
            index,
            grid,
            previous,
            job,
            clear,
            view,
            settings,
        } = work;
        let images = self.images.as_ref().expect("resize precedes rendering");
        let mut parameters = [[0.0_f32; 4]; ROWS];
        let [cx, cy, scale] = view.preview_f32(images.size[1]);
        parameters[0] = [cx, cy, scale, 0.0];
        parameters[1] = [
            images.size[0] as f32,
            images.size[1] as f32,
            settings.max_iterations.clamp(1, MAX_ITERATIONS) as f32,
            settings.palette.stops().len() as f32,
        ];
        parameters[2] = [
            u8::from(settings.palette.repeat) as f32,
            u8::from(previous.is_some()) as f32,
            job.begin as f32,
            job.end as f32,
        ];
        let [r, g, b] = settings.interior.map(|c| f32::from(c) / 255.0);
        parameters[3] = [r, g, b, 1.0];
        parameters[4] = grid.uniform();
        if let Some(previous) = previous {
            parameters[5] = previous.uniform();
            parameters[7] = [previous.size[0] as f32, previous.size[1] as f32, 0.0, 0.0];
        }
        parameters[6] = [
            job.rect.origin[0] as f32,
            job.rect.origin[1] as f32,
            job.rect.size[0] as f32,
            job.rect.size[1] as f32,
        ];
        if self.perturbation {
            assert!(
                self.reference_count >= 2,
                "reference must be uploaded before perturbation"
            );
            let [scale, exponent] = super::orbit::pixel_scale(view, images.size[1]);
            parameters[8] = [1.0, self.reference_count as f32, scale, exponent];
        }
        for (dst, stop) in parameters[9..].iter_mut().zip(settings.palette.stops()) {
            let [r, g, b] = stop.color.map(|c| f32::from(c) / 255.0);
            *dst = [r, g, b, stop.position];
        }
        self.graphics
            .queue()
            .write_buffer(&self.parameters, 0, bytemuck::cast_slice(&parameters));
        let mut encoder = self
            .graphics
            .device()
            .create_command_encoder(&Default::default());
        if clear {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear next level"),
                color_attachments: &[Some(attachment(&images.levels[index].view, true))],
                ..Default::default()
            });
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fractal patch samples"),
                color_attachments: &[Some(attachment(&self.scratch.view, false))],
                ..Default::default()
            });
            pass.set_viewport(
                0.0,
                0.0,
                job.rect.size[0] as f32,
                job.rect.size[1] as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(0, 0, job.rect.size[0], job.rect.size[1]);
            pass.set_pipeline(&self.sample);
            pass.set_bind_group(0, &images.bindings[index], &[]);
            pass.draw(0..3, 0..1);
        }
        let mut dst = images.levels[index].texture.as_image_copy();
        dst.origin = wgpu::Origin3d {
            x: job.rect.origin[0],
            y: job.rect.origin[1],
            z: 0,
        };
        encoder.copy_texture_to_texture(
            self.scratch.texture.as_image_copy(),
            dst,
            wgpu::Extent3d {
                width: job.rect.size[0],
                height: job.rect.size[1],
                depth_or_array_layers: 1,
            },
        );
        self.graphics.queue().submit([encoder.finish()])
    }

    pub fn publish(&self, index: usize, rect: Rect) {
        let images = self.images.as_ref().expect("resize precedes rendering");
        let mut encoder = self
            .graphics
            .device()
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("publish completed fractal patch"),
                color_attachments: &[Some(attachment(&images.display.view, false))],
                ..Default::default()
            });
            pass.set_pipeline(&self.resolve);
            pass.set_bind_group(0, &images.bindings[index], &[]);
            pass.set_scissor_rect(rect.origin[0], rect.origin[1], rect.size[0], rect.size[1]);
            pass.draw(0..3, 0..1);
        }
        self.graphics.queue().submit([encoder.finish()]);
    }

    pub fn display(&self) -> Option<Display> {
        self.images.as_ref().map(|images| Display {
            graphics: self.graphics.clone(),
            pipeline: self.present.clone(),
            parameters: self.viewport.clone(),
            bindings: images.display_binding.clone(),
        })
    }

    #[cfg(test)]
    pub fn draw(&self, target: &mut impl Target) {
        if let Some(display) = self.display() {
            display.draw(target);
        }
    }
}

/// Presentation resources can be cloned to the window thread. Only that thread
/// writes these uniforms; sample/resolve uniforms belong to the rendering worker.
#[derive(Clone)]
pub struct Display {
    graphics: Graphics,
    pipeline: wgpu::RenderPipeline,
    parameters: wgpu::Buffer,
    bindings: wgpu::BindGroup,
}

impl Display {
    /// Submit the target before drawing another viewport with this display.
    pub fn draw(&self, target: &mut impl Target) {
        let (x, y) = target.origin();
        let (w, h) = target.size();
        self.graphics.queue().write_buffer(
            &self.parameters,
            0,
            bytemuck::cast_slice(&[x as f32, y as f32, w as f32, h as f32]),
        );
        let view = target.view().clone();
        let mut pass = target
            .encoder()
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("display fractal"),
                color_attachments: &[Some(attachment(&view, false))],
                ..Default::default()
            });
        pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub struct Work<'a> {
    pub index: usize,
    pub grid: Grid,
    pub previous: Option<Grid>,
    pub job: Job,
    pub clear: bool,
    pub view: &'a View,
    pub settings: &'a Settings,
}

fn attachment(view: &wgpu::TextureView, clear: bool) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        resolve_target: None,
        depth_slice: None,
        ops: wgpu::Operations {
            load: if clear {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Load
            },
            store: wgpu::StoreOp::Store,
        },
    }
}
