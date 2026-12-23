//! Draws a match: the map first, then everything over it.

use vello::peniko::Color;
use vello::{AaConfig, AaSupport, RenderParams, RendererOptions};

use crate::game::{self, Game};
use crate::render::Renderer;
use crate::ui::paint::Painter;
use crate::ui::{look, paint};

/// Draws a match onto any texture view: the map first, then everything Vello paints.
pub struct Canvas {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    map: Option<Renderer>,
    painter: Painter,
    vello: vello::Renderer,
    layer: Option<(wgpu::TextureView, (u32, u32))>,
    blitter: wgpu::util::TextureBlitter,
}

impl Canvas {
    /// `format` must not convert to sRGB: everything is drawn in sRGB already.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let options = RendererOptions {
            use_cpu: false,
            antialiasing_support: AaSupport::area_only(),
            num_init_threads: None,
            pipeline_cache: None,
        };
        Self {
            vello: vello::Renderer::new(&device, options).expect("vello's shaders compile"),
            blitter: wgpu::util::TextureBlitterBuilder::new(&device, format)
                .blend_state(wgpu::BlendState::ALPHA_BLENDING)
                .build(),
            painter: Painter::default(),
            map: None,
            layer: None,
            device,
            queue,
            format,
        }
    }

    pub fn draw(&mut self, game: &mut Game, dt: f32, to: &wgpu::TextureView) {
        if std::mem::take(&mut game.fresh) || self.map.is_none() {
            self.map = Some(Renderer::new(&self.device, self.format, &game.world));
        }
        let (view, paints) = (game.view(), look::paints(&game.world, game::ME));
        let map = self.map.as_mut().expect("made above");
        map.draw(&self.device, &self.queue, &mut game.world, &view, &paints, dt, to);

        paint(&mut self.painter, game);
        let size = (game.screen.x as u32, game.screen.y as u32);
        if self.layer.as_ref().is_none_or(|l| l.1 != size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vello"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            self.layer = Some((texture.create_view(&Default::default()), size));
        }
        let layer = &self.layer.as_ref().expect("made above").0;
        let params = RenderParams {
            base_color: Color::TRANSPARENT,
            width: size.0,
            height: size.1,
            antialiasing_method: AaConfig::Area,
        };
        self.vello
            .render_to_texture(&self.device, &self.queue, &self.painter.scene, layer, &params)
            .expect("vello draws the scene");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.blitter.copy(&self.device, &mut encoder, layer, to);
        self.queue.submit([encoder.finish()]);
    }
}
