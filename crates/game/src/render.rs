//! Draws the map. The CPU only uploads the tiles that changed; the GPU does the rest.

use shaders::{Paint, View};
use sim::World;
use wgpu::util::DeviceExt;

/// Conquered land shows up spread over this long, so fronts creep instead of jumping with
/// each tick.
const REVEAL: f32 = 0.1;
/// Changed tiles this close go up in one piece, with whatever is between them.
const GAP: u32 = 512;

pub struct Renderer {
    tiles: wgpu::Buffer,
    view: wgpu::Buffer,
    paints: wgpu::Buffer,
    map: (wgpu::RenderPipeline, wgpu::BindGroup),
    /// The map as shown.
    shown: Vec<u32>,
    /// Tiles that changed but aren't shown yet, oldest last.
    hidden: Vec<u32>,
}

impl Renderer {
    /// `format` must not convert to sRGB: the shader already gives sRGB colors.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, world: &World) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shaders"),
            source: wgpu::util::make_spirv(include_bytes!(concat!(env!("OUT_DIR"), "/shaders.spv"))),
        });
        let tiles = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tiles"),
            contents: bytemuck::cast_slice(&world.tiles),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let buffer = |label, size: usize, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let view = buffer("view", size_of::<View>(), wgpu::BufferUsages::UNIFORM);
        let size = size_of::<Paint>() * world.players.len();
        let paints = buffer("paints", size, wgpu::BufferUsages::STORAGE);
        let draw = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("map"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("screen_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("map_fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let entries = [&view, &tiles, &paints];
        let entries = [0, 1, 2]
            .map(|i| wgpu::BindGroupEntry { binding: i as u32, resource: entries[i].as_entire_binding() });
        let layout = &draw.get_bind_group_layout(0);
        let group =
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries });
        Self { tiles, view, paints, map: (draw, group), shown: world.tiles.clone(), hidden: Vec::new() }
    }

    /// Uploads the part of the changed tiles that's due after `dt` more seconds.
    fn reveal(&mut self, queue: &wgpu::Queue, world: &mut World, dt: f32) {
        if !world.changed.is_empty() {
            // Whatever is left from the last tick is late.
            let late = std::mem::take(&mut self.hidden);
            let mut new = std::mem::take(&mut world.changed);
            new.reverse();
            new.extend(late);
            self.hidden = new;
        }
        let due = (self.hidden.len() as f32 * (dt / REVEAL).min(1.0)).ceil() as usize;
        let mut now = self.hidden.split_off(self.hidden.len() - due.max(400).min(self.hidden.len()));
        now.sort_unstable();
        now.iter().for_each(|&t| self.shown[t as usize] = world.tiles[t as usize]);
        for run in now.chunk_by(|a, b| b - a < GAP) {
            let range = run[0] as usize..run[run.len() - 1] as usize + 1;
            queue.write_buffer(&self.tiles, range.start as u64 * 4, bytemuck::cast_slice(&self.shown[range]));
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &mut World,
        view: &View,
        paints: &[Paint],
        dt: f32,
        to: &wgpu::TextureView,
    ) {
        self.reveal(queue, world, dt);
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(view));
        queue.write_buffer(&self.paints, 0, bytemuck::cast_slice(paints));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.map.0);
            pass.set_bind_group(0, &self.map.1, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}
