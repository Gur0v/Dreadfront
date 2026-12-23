//! Draws the world. The CPU only uploads the rows that changed; the GPU does the rest.

use shaders::{Flood, JUMPS, View, WORKGROUP};
use sim::World;
use spirv_std::glam::UVec2;
use wgpu::util::DeviceExt;

pub struct Renderer {
    tiles: wgpu::Buffer,
    view: wgpu::Buffer,
    /// The border passes, in order: one that seeds the flood, then one per jump.
    passes: Vec<(wgpu::ComputePipeline, wgpu::BindGroup)>,
    map: (wgpu::RenderPipeline, wgpu::BindGroup),
    groups: UVec2,
    /// The border passes are out of date.
    dirty: bool,
    #[cfg(test)]
    seeds: wgpu::Buffer,
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffers: [&wgpu::Buffer; 3],
) -> wgpu::BindGroup {
    let entries = [0, 1, 2]
        .map(|i| wgpu::BindGroupEntry { binding: i as u32, resource: buffers[i].as_entire_binding() });
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

impl Renderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, world: &World) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shaders"),
            source: wgpu::util::make_spirv(include_bytes!(env!("SHADERS_SPV"))),
        });
        let tiles = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tiles"),
            contents: bytemuck::cast_slice(&world.tiles),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Each pass reads what the one before it wrote.
        let seeds = [0, 1].map(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("seeds"),
                size: tiles.size(),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });

        let compute = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let map = UVec2::new(world.width, world.height);
        let pass = |pipeline: &wgpu::ComputePipeline, jump, from, to| {
            let flood = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("flood"),
                contents: bytemuck::bytes_of(&Flood { map, jump, pad: 0 }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            (pipeline.clone(), bind(device, &pipeline.get_bind_group_layout(0), [&flood, from, to]))
        };
        let flood = compute("flood");
        let mut passes = vec![pass(&compute("seed"), 0, &tiles, &seeds[0])];
        for (i, jump) in JUMPS.into_iter().enumerate() {
            passes.push(pass(&flood, jump, &seeds[i % 2], &seeds[(i + 1) % 2]));
        }
        let seeds = &seeds[JUMPS.len() % 2];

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
        let group = bind(device, &draw.get_bind_group_layout(0), [&view, &tiles, seeds]);
        Self {
            #[cfg(test)]
            seeds: seeds.clone(),
            tiles,
            view,
            passes,
            map: (draw, group),
            groups: UVec2::new(map.x.div_ceil(WORKGROUP), map.y.div_ceil(WORKGROUP)),
            dirty: true,
        }
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &mut World,
        view: &View,
        to: &wgpu::TextureView,
    ) {
        if let (Some(first), Some(last)) = (world.changed.iter().min(), world.changed.iter().max()) {
            let changed = *first as usize..*last as usize + 1;
            queue.write_buffer(
                &self.tiles,
                changed.start as u64 * 4,
                bytemuck::cast_slice(&world.tiles[changed]),
            );
            world.changed.clear();
            self.dirty = true;
        }
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(view));

        let mut encoder = device.create_command_encoder(&Default::default());
        if std::mem::take(&mut self.dirty) {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            for (pipeline, group) in &self.passes {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.dispatch_workgroups(self.groups.x, self.groups.y, 1);
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use spirv_std::glam::Vec2;

    fn read(device: &wgpu::Device, buffer: &wgpu::Buffer) -> Vec<u8> {
        buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        buffer.get_mapped_range(..).unwrap().to_vec()
    }

    /// Plays a match, draws it on the real GPU, and checks the border flood against a
    /// brute-force search. `DREADFRONT_SHOT=file.ppm` saves the picture.
    #[test]
    fn draws_borders_where_they_are() {
        const SIZE: (u32, u32) = (1280, 720);
        let mut world = World::new(512, 288, 12, 5);
        for _ in 0..700 {
            let orders = world.bot_orders(1..=12);
            world.step(&orders);
        }
        let (device, queue) = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = instance.request_adapter(&Default::default()).await.expect("a GPU");
            adapter.request_device(&Default::default()).await.unwrap()
        });
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut renderer = Renderer::new(&device, format, &world);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = View {
            center: Vec2::new(256.0, 144.0),
            screen: Vec2::new(SIZE.0 as f32, SIZE.1 as f32),
            map: UVec2::new(world.width, world.height),
            zoom: 2.5,
            time: 0.0,
        };
        renderer.draw(&device, &queue, &mut world, &view, &target.create_view(&Default::default()));

        let download = |size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let (pixels, seeds) = (download(SIZE.0 as u64 * SIZE.1 as u64 * 4), download(renderer.seeds.size()));
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&renderer.seeds, 0, &seeds, 0, seeds.size());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &pixels,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE.0 * 4),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
        queue.submit([encoder.finish()]);
        let (pixels, seeds) = (read(&device, &pixels), read(&device, &seeds));
        if let Ok(path) = std::env::var("DREADFRONT_SHOT") {
            let mut ppm = format!("P6 {} {} 255\n", SIZE.0, SIZE.1).into_bytes();
            ppm.extend(pixels.chunks(4).flat_map(|p| &p[..3]));
            std::fs::write(path, ppm).unwrap();
        }

        let seeds: &[u32] = &bytemuck::pod_collect_to_vec(&seeds);
        let (w, h) = (world.width as i32, world.height as i32);
        let owner = |x: i32, y: i32| tile::owner(world.tiles[(y * w + x) as usize]);
        let is_border = |x: i32, y: i32| {
            owner(x, y) != tile::NOBODY
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx >= 0 && ny >= 0 && nx < w && ny < h && owner(nx, ny) != owner(x, y)
                })
        };
        let mut checked = 0;
        for (x, y) in (0..h).step_by(3).flat_map(|y| (0..w).step_by(3).map(move |x| (x, y))) {
            let nearest = (-8..=8)
                .flat_map(|dy| (-8..=8).map(move |dx| (dx, dy)))
                .filter(|(dx, dy)| (0..w).contains(&(x + dx)) && (0..h).contains(&(y + dy)))
                .filter(|(dx, dy)| is_border(x + dx, y + dy))
                .map(|(dx, dy)| ((dx * dx + dy * dy) as f32).sqrt())
                .min_by(f32::total_cmp);
            let Some(nearest) = nearest.filter(|d| *d <= 8.0) else { continue };
            let seed = seeds[(y * w + x) as usize] as i32;
            assert_ne!(seed, -1, "no border found near {x},{y}");
            assert!(is_border(seed % w, seed / w), "{x},{y} points at a tile that is no border");
            let found = (((seed % w - x).pow(2) + (seed / w - y).pow(2)) as f32).sqrt();
            // Jump flooding is allowed to miss the very nearest by a little.
            assert!(found <= nearest + 1.0, "{x},{y}: found {found}, nearest {nearest}");
            checked += 1;
        }
        assert!(checked > 1000, "only {checked} tiles near a border");
        let brightest = pixels.chunks(4).map(|p| p[..3].iter().max().unwrap()).max().unwrap();
        assert!(*brightest > 100, "the picture is nearly black");
    }
}
