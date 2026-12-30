use super::*;

const IMAGE_CACHE_BUDGET_BYTES: usize = 192 * 1024 * 1024;

const IMAGE_SHADER_SRC: &str = r#"
struct VertexInput {
    @location(0) corner: vec2<f32>,
};

struct InstanceInput {
    @location(1) ndc_offset: vec2<f32>,
    @location(2) ndc_size: vec2<f32>,
    @location(3) uv: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var image_texture: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

@vertex
fn vs_main(vert: VertexInput, inst: InstanceInput) -> VertexOutput {
    var out: VertexOutput;
    let pos = inst.ndc_offset + vert.corner * inst.ndc_size;
    out.position = vec4<f32>(pos, 0.0, 1.0);
    out.uv = mix(inst.uv.xy, inst.uv.zw, vert.corner);
    return out;
}

@fragment
fn fs_straight(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(image_texture, image_sampler, in.uv);
}

@fragment
fn fs_premultiplied(in: VertexOutput) -> @location(0) vec4<f32> {
    let color = textureSample(image_texture, image_sampler, in.uv);
    return vec4<f32>(color.rgb * color.a, color.a);
}
"#;

const IMAGE_INSTANCE_BYTES: u64 = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImageGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub uv: [f32; 4],
}

pub(crate) fn image_geometry(
    origin_x: f32,
    origin_y: f32,
    cell_width: f32,
    cell_height: f32,
    placement: &monkeyshell_vt::ImagePlacement,
) -> Option<ImageGeometry> {
    let image_width = placement.image.width as f32;
    let image_height = placement.image.height as f32;
    if image_width <= 0.0 || image_height <= 0.0 || placement.cols == 0 || placement.rows == 0 {
        return None;
    }
    let src_x = (placement.src_x as f32).min(image_width);
    let src_y = (placement.src_y as f32).min(image_height);
    let src_w = if placement.src_w == 0 { image_width - src_x } else { (placement.src_w as f32).min(image_width - src_x) };
    let src_h = if placement.src_h == 0 { image_height - src_y } else { (placement.src_h as f32).min(image_height - src_y) };
    if src_w <= 0.0 || src_h <= 0.0 {
        return None;
    }
    let x = origin_x + placement.col as f32 * cell_width + placement.offset_x as f32;
    let y = origin_y + placement.viewport_row as f32 * cell_height + placement.offset_y as f32;
    let width = placement.cols as f32 * cell_width - placement.offset_x as f32;
    let height = placement.rows as f32 * cell_height - placement.offset_y as f32;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(ImageGeometry {
        x,
        y,
        width,
        height,
        uv: [src_x / image_width, src_y / image_height, (src_x + src_w) / image_width, (src_y + src_h) / image_height],
    })
}

pub(crate) fn clip_to_scissor(
    rect: (f32, f32, f32, f32),
    clip: (f32, f32, f32, f32),
    surface: (u32, u32),
) -> Option<[u32; 4]> {
    let left = rect.0.max(clip.0).max(0.0);
    let top = rect.1.max(clip.1).max(0.0);
    let right = (rect.0 + rect.2).min(clip.0 + clip.2).min(surface.0 as f32);
    let bottom = (rect.1 + rect.3).min(clip.1 + clip.3).min(surface.1 as f32);
    if right <= left || bottom <= top {
        return None;
    }
    let x = left.floor() as u32;
    let y = top.floor() as u32;
    let w = (right.ceil() as u32).saturating_sub(x).max(1);
    let h = (bottom.ceil() as u32).saturating_sub(y).max(1);
    Some([x, y, w.min(surface.0 - x.min(surface.0)), h.min(surface.1 - y.min(surface.1))])
}

pub(crate) struct CachedImage {
    generation: u64,
    bind_group: wgpu::BindGroup,
    bytes: usize,
    last_used: u64,
}

#[derive(Default)]
pub(crate) struct ImageCache {
    entries: HashMap<(u64, u32), CachedImage>,
    clock: u64,
    bytes: usize,
}

impl ImageCache {
    fn evict_to_budget(&mut self, keep: &[(u64, u32)]) {
        while self.bytes > IMAGE_CACHE_BUDGET_BYTES {
            let victim = self
                .entries
                .iter()
                .filter(|(key, _)| !keep.contains(key))
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| *key);
            let Some(key) = victim else { break };
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
            }
        }
    }

    pub(crate) fn forget_pane(&mut self, live_panes: &[u64]) {
        let dead: Vec<(u64, u32)> = self
            .entries
            .keys()
            .filter(|(pane, _)| !live_panes.contains(pane))
            .copied()
            .collect();
        for key in dead {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
            }
        }
    }
}

pub(crate) struct ImageDraw {
    key: (u64, u32),
    scissor: [u32; 4],
    instance_index: u32,
}

#[derive(Default)]
pub(crate) struct ImageFrame {
    buffer: Option<wgpu::Buffer>,
    below_text: Vec<ImageDraw>,
    above_text: Vec<ImageDraw>,
}

impl ImageFrame {
    pub(crate) fn is_empty(&self) -> bool {
        self.below_text.is_empty() && self.above_text.is_empty()
    }
}

pub(crate) fn build_image_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("monkeyshell_renderer image bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

pub(crate) fn build_image_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    premultiplied_alpha: bool,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("monkeyshell_renderer image shader"),
        source: wgpu::ShaderSource::Wgsl(IMAGE_SHADER_SRC.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("monkeyshell_renderer image pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("monkeyshell_renderer image pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: IMAGE_INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![1 => Float32x2, 2 => Float32x2, 3 => Float32x4],
                }),
            ],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(if premultiplied_alpha { "fs_premultiplied" } else { "fs_straight" }),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(if premultiplied_alpha {
                    wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING
                } else {
                    wgpu::BlendState::ALPHA_BLENDING
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl<'window> Renderer<'window> {
    pub fn set_pane_images(&mut self, pane_id: u64, images: Vec<monkeyshell_vt::ImagePlacement>) {
        if images.is_empty() {
            self.pane_images.remove(&pane_id);
        } else {
            self.pane_images.insert(pane_id, images);
        }
    }

    fn upload_image(&mut self, pane_id: u64, image: &monkeyshell_vt::Image) -> bool {
        let max_side = self.device.limits().max_texture_dimension_2d;
        if image.width == 0 || image.height == 0 || image.width > max_side || image.height > max_side {
            return false;
        }
        self.image_cache.clock += 1;
        let clock = self.image_cache.clock;
        let key = (pane_id, image.id);
        if let Some(entry) = self.image_cache.entries.get_mut(&key)
            && entry.generation == image.generation
        {
            entry.last_used = clock;
            return true;
        }
        if let Some(old) = self.image_cache.entries.remove(&key) {
            self.image_cache.bytes = self.image_cache.bytes.saturating_sub(old.bytes);
        }
        let size = wgpu::Extent3d {
            width: image.width,
            height: image.height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("monkeyshell_renderer terminal image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            image.rgba.as_slice(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("monkeyshell_renderer terminal image bind group"),
            layout: &self.image_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                },
            ],
        });
        let bytes = image.rgba.len();
        self.image_cache.bytes += bytes;
        self.image_cache.entries.insert(
            key,
            CachedImage {
                generation: image.generation,
                bind_group,
                bytes,
                last_used: clock,
            },
        );
        true
    }

    pub(crate) fn prepare_images(
        &mut self,
        panels: &[PanelView<'_>],
        cell_sizes: &[(f32, f32)],
    ) -> ImageFrame {
        let live: Vec<u64> = panels.iter().map(|panel| panel.pane_id).collect();
        self.image_cache.forget_pane(&live);
        self.pane_images.retain(|pane_id, _| live.contains(pane_id));
        if self.pane_images.is_empty() {
            return ImageFrame::default();
        }
        let surface = (self.surface_config.width, self.surface_config.height);
        let surface_f = (surface.0 as f32, surface.1 as f32);
        let mut instances: Vec<u8> = Vec::new();
        let mut frame = ImageFrame::default();
        let mut keep: Vec<(u64, u32)> = Vec::new();
        for (panel, &(cell_width, cell_height)) in panels.iter().zip(cell_sizes.iter()) {
            let Some(images) = self.pane_images.get(&panel.pane_id).cloned() else {
                continue;
            };
            let origin_x = panel.x + CONTENT_PADDING_PX;
            let origin_y = panel.y + CONTENT_PADDING_PX;
            let clip = (panel.x, panel.y, panel.width, panel.height);
            for placement in &images {
                let Some(geometry) = image_geometry(origin_x, origin_y, cell_width, cell_height, placement) else {
                    continue;
                };
                let Some(scissor) = clip_to_scissor(
                    (geometry.x, geometry.y, geometry.width, geometry.height),
                    clip,
                    surface,
                ) else {
                    continue;
                };
                if !self.upload_image(panel.pane_id, &placement.image) {
                    continue;
                }
                let key = (panel.pane_id, placement.image.id);
                keep.push(key);
                let (ndc_offset, ndc_size) =
                    Self::pixel_rect_to_ndc(geometry.x, geometry.y, geometry.width, geometry.height, surface_f.0, surface_f.1);
                let index = (instances.len() as u64 / IMAGE_INSTANCE_BYTES) as u32;
                for value in ndc_offset.iter().chain(ndc_size.iter()).chain(geometry.uv.iter()) {
                    instances.extend_from_slice(&value.to_ne_bytes());
                }
                let draw = ImageDraw {
                    key,
                    scissor,
                    instance_index: index,
                };
                if placement.z < 0 {
                    frame.below_text.push(draw);
                } else {
                    frame.above_text.push(draw);
                }
            }
        }
        self.image_cache.evict_to_budget(&keep);
        if !instances.is_empty() {
            frame.buffer = Some(Self::create_init_buffer(
                &self.device,
                "monkeyshell_renderer image instances",
                wgpu::BufferUsages::VERTEX,
                &instances,
            ));
        }
        frame
    }

    pub(crate) fn draw_image_batch(&self, pass: &mut wgpu::RenderPass<'_>, frame: &ImageFrame, above_text: bool) {
        let draws = if above_text { &frame.above_text } else { &frame.below_text };
        let Some(buffer) = frame.buffer.as_ref() else {
            return;
        };
        if draws.is_empty() {
            return;
        }
        pass.set_pipeline(&self.image_pipeline);
        pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
        for draw in draws {
            let Some(entry) = self.image_cache.entries.get(&draw.key) else {
                continue;
            };
            let start = draw.instance_index as u64 * IMAGE_INSTANCE_BYTES;
            pass.set_scissor_rect(draw.scissor[0], draw.scissor[1], draw.scissor[2], draw.scissor[3]);
            pass.set_bind_group(0, &entry.bind_group, &[]);
            pass.set_vertex_buffer(1, buffer.slice(start..start + IMAGE_INSTANCE_BYTES));
            pass.draw(0..4, 0..1);
        }
        pass.set_scissor_rect(0, 0, self.surface_config.width, self.surface_config.height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn placement(col: u16, row: i32, cols: u16, rows: u16) -> monkeyshell_vt::ImagePlacement {
        monkeyshell_vt::ImagePlacement {
            image: monkeyshell_vt::Image {
                id: 1,
                width: 100,
                height: 50,
                rgba: Arc::new(vec![0; 100 * 50 * 4]),
                generation: 1,
            },
            viewport_row: row,
            col,
            cols,
            rows,
            src_x: 0,
            src_y: 0,
            src_w: 0,
            src_h: 0,
            offset_x: 0,
            offset_y: 0,
            z: 0,
        }
    }

    #[test]
    fn geometry_places_the_image_on_the_cell_grid() {
        let geometry = image_geometry(4.0, 4.0, 10.0, 20.0, &placement(2, 3, 5, 2)).unwrap();
        assert_eq!((geometry.x, geometry.y, geometry.width, geometry.height), (24.0, 64.0, 50.0, 40.0));
        assert_eq!(geometry.uv, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn geometry_applies_the_source_crop_to_the_uv_rectangle() {
        let mut crop = placement(0, 0, 2, 1);
        crop.src_x = 25;
        crop.src_y = 10;
        crop.src_w = 50;
        crop.src_h = 20;
        let geometry = image_geometry(0.0, 0.0, 10.0, 10.0, &crop).unwrap();
        assert_eq!(geometry.uv, [0.25, 0.2, 0.75, 0.6]);
    }

    #[test]
    fn geometry_clamps_a_crop_that_exceeds_the_image() {
        let mut crop = placement(0, 0, 2, 1);
        crop.src_x = 90;
        crop.src_w = 500;
        let geometry = image_geometry(0.0, 0.0, 10.0, 10.0, &crop).unwrap();
        assert_eq!(geometry.uv, [0.9, 0.0, 1.0, 1.0]);
        crop.src_x = 400;
        assert!(image_geometry(0.0, 0.0, 10.0, 10.0, &crop).is_none());
    }

    #[test]
    fn geometry_shifts_by_the_pixel_offsets_inside_the_first_cell() {
        let mut shifted = placement(1, 1, 2, 2);
        shifted.offset_x = 3;
        shifted.offset_y = 5;
        let geometry = image_geometry(0.0, 0.0, 10.0, 20.0, &shifted).unwrap();
        assert_eq!((geometry.x, geometry.y, geometry.width, geometry.height), (13.0, 25.0, 17.0, 35.0));
    }

    #[test]
    fn geometry_supports_a_row_above_the_viewport() {
        let geometry = image_geometry(0.0, 0.0, 10.0, 20.0, &placement(0, -1, 2, 3)).unwrap();
        assert_eq!(geometry.y, -20.0);
    }

    #[test]
    fn degenerate_placements_have_no_geometry() {
        assert!(image_geometry(0.0, 0.0, 10.0, 10.0, &placement(0, 0, 0, 1)).is_none());
        assert!(image_geometry(0.0, 0.0, 10.0, 10.0, &placement(0, 0, 1, 0)).is_none());
    }

    #[test]
    fn scissor_is_the_intersection_with_the_pane_and_the_surface() {
        let scissor = clip_to_scissor((50.0, -10.0, 100.0, 60.0), (60.0, 0.0, 200.0, 30.0), (400, 300)).unwrap();
        assert_eq!(scissor, [60, 0, 90, 30]);
    }

    #[test]
    fn scissor_is_clamped_inside_the_surface() {
        let scissor = clip_to_scissor((350.0, 250.0, 100.0, 100.0), (0.0, 0.0, 1000.0, 1000.0), (400, 300)).unwrap();
        assert_eq!(scissor, [350, 250, 50, 50]);
    }

    #[test]
    fn scissor_is_none_when_nothing_is_visible() {
        assert!(clip_to_scissor((500.0, 0.0, 10.0, 10.0), (0.0, 0.0, 400.0, 300.0), (400, 300)).is_none());
        assert!(clip_to_scissor((0.0, 0.0, 10.0, 10.0), (100.0, 100.0, 50.0, 50.0), (400, 300)).is_none());
    }
}
