//! One fullscreen triangle shades the target directly, with one f32 Mandelbrot
//! sample at each physical pixel center. There is no resolution scaling,
//! multisampling, accumulation, or intermediate image. The fixed iteration cap,
//! escape radius, and palette live in `mandelbrot.wgsl`.
//!
//! Points that have not escaped at the cap are black; this is not proof of set
//! membership. Deep zooms eventually lose detail to f32 roundoff. Each renderer
//! owns one parameter buffer: submit a draw before updating it for another view.

use crate::view::View;
use wgame::{
    gfx::{Graphics, Target},
    glam::Vec2,
};

pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    parameters: wgpu::Buffer,
    bindings: wgpu::BindGroup,
}

impl Renderer {
    pub fn new(graphics: &Graphics) -> Self {
        let device = graphics.device();
        let parameters = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Mandelbrot view"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Mandelbrot parameters"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(32),
                },
                count: None,
            }],
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Mandelbrot view"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: parameters.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Mandelbrot"),
            source: wgpu::ShaderSource::Wgsl(include_str!("mandelbrot.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Mandelbrot"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Mandelbrot"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: graphics.format(),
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
        });
        Self {
            pipeline,
            parameters,
            bindings,
        }
    }

    pub fn draw(&self, target: &mut impl Target, view: &View) {
        let (width, height) = target.size();
        let (x, y) = target.origin();
        // Two vec4<f32> fields, matching the WGSL uniform's 16-byte alignment.
        let parameters = [
            view.center.x,
            view.center.y,
            view.units_per_pixel(Vec2::new(width as f32, height as f32)),
            0.0,
            x as f32,
            y as f32,
            width as f32,
            height as f32,
        ];
        target
            .state()
            .queue()
            .write_buffer(&self.parameters, 0, bytemuck::cast_slice(&parameters));
        let attachment = target.view().clone();
        let mut pass = target
            .encoder()
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Mandelbrot"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &attachment,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(x, y, width, height);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests;
