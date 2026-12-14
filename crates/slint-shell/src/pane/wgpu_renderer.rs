//! Live WGPU 30 surface renderer for `slint-shell`.
//!
//! Renders kernel `Surface` grids directly onto offscreen `wgpu::Texture`
//! targets using `GpuGlyphAtlas`, then hands the texture zero-copy to Slint
//! via `slint::Image::try_from(texture)`.

use kernel::render::gpu_atlas::{
    GpuGlyphAtlas, build_decoration_rects, build_glyph_instances, build_rect_instances,
    glyphs_to_vertices, rects_to_vertices,
};
use kernel::render::surface::Surface;
use slint::wgpu_30::wgpu;

use crate::pane::cell_size;
use crate::pane::markers::GutterMarker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetSlot {
    Pane,
    Gutter,
}

struct OffscreenTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

/// Two-slot ping-pong ring so consecutive frames alternate between distinct
/// `wgpu::Texture` handles: Slint compares `slint::Image` by texture identity
/// and drops updates when a single texture is reused in place.
struct TargetRing {
    slots: [Option<OffscreenTarget>; 2],
    next: usize,
}

impl TargetRing {
    fn new() -> Self {
        Self {
            slots: [None, None],
            next: 0,
        }
    }

    fn take_slot_index(&mut self) -> usize {
        let idx = self.next;
        self.next ^= 1;
        idx
    }
}

pub(crate) struct WgpuSurfaceRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: wgpu::Buffer,
    vertex_buf: wgpu::Buffer,
    vertex_capacity: usize,
    atlas_texture: Option<wgpu::Texture>,
    atlas_size: (u32, u32),
    bind_group: Option<wgpu::BindGroup>,
    pane_targets: TargetRing,
    gutter_targets: TargetRing,
}

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const VERTEX_STRIDE: usize = 8 * std::mem::size_of::<f32>();

impl WgpuSurfaceRenderer {
    pub(crate) fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("magma-surface-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("surface.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("magma-surface-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("magma-surface-layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let vertex_attrs = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 8,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
        ];

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("magma-surface-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_STRIDE as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &vertex_attrs,
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("magma-atlas-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("magma-surface-uniforms"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let initial_cap = 4096;
        let vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("magma-surface-vertices"),
            size: (initial_cap * VERTEX_STRIDE) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            device,
            queue,
            pipeline,
            bind_group_layout,
            sampler,
            uniform_buf,
            vertex_buf,
            vertex_capacity: initial_cap,
            atlas_texture: None,
            atlas_size: (0, 0),
            bind_group: None,
            pane_targets: TargetRing::new(),
            gutter_targets: TargetRing::new(),
        }
    }

    fn sync_atlas(&mut self, atlas: &mut GpuGlyphAtlas) {
        let size = (atlas.atlas_width.max(1), atlas.atlas_height.max(1));
        if self.atlas_texture.is_some() && self.atlas_size == size && !atlas.needs_rebuild() {
            return;
        }
        if self.atlas_size != size || self.atlas_texture.is_none() {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("magma-glyph-atlas"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("magma-surface-bg"),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.atlas_texture = Some(tex);
            self.atlas_size = size;
            self.bind_group = Some(bg);
        }

        if let Some(tex) = &self.atlas_texture {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &atlas.atlas_pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.0 * 4),
                    rows_per_image: Some(size.1),
                },
                wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
            );
            atlas.mark_clean();
        }
    }

    fn ensure_target(&mut self, slot: TargetSlot, width: u32, height: u32) -> &OffscreenTarget {
        let ring = match slot {
            TargetSlot::Pane => &mut self.pane_targets,
            TargetSlot::Gutter => &mut self.gutter_targets,
        };
        let idx = ring.take_slot_index();
        let target_slot = &mut ring.slots[idx];
        let needs_new = target_slot
            .as_ref()
            .is_none_or(|t| t.width != width || t.height != height);
        if needs_new {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(match slot {
                    TargetSlot::Pane => "magma-pane-target",
                    TargetSlot::Gutter => "magma-gutter-target",
                }),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            *target_slot = Some(OffscreenTarget {
                texture,
                view,
                width,
                height,
            });
        }
        target_slot.as_ref().unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_surface(
        &mut self,
        slot: TargetSlot,
        surface: &Surface,
        atlas: &mut GpuGlyphAtlas,
        cell_w: u32,
        cell_h: u32,
        scale: f32,
        default_bg: (u8, u8, u8),
        markers: &[GutterMarker],
    ) -> Option<(slint::Image, u32, u32)> {
        let (dw, dh) = cell_size(cell_w, cell_h, scale);
        let pw = (surface.width as u32 * dw).max(1);
        let ph = (surface.height as u32 * dh).max(1);

        self.sync_atlas(atlas);
        let clear = [
            default_bg.0 as f32 / 255.0,
            default_bg.1 as f32 / 255.0,
            default_bg.2 as f32 / 255.0,
            1.0,
        ];

        let rects = build_rect_instances(surface, dw as f32, dh as f32, 0.0, 0.0, clear, false);
        let glyphs = build_glyph_instances(surface, atlas, dw as f32, dh as f32, 0.0, 0.0, false);
        let decos = build_decoration_rects(surface, dw as f32, dh as f32, 0.0, 0.0, false);

        let mut verts = rects_to_vertices(&rects, atlas.atlas_width, atlas.atlas_height);
        verts.extend(glyphs_to_vertices(&glyphs, dw as f32, dh as f32));
        verts.extend(rects_to_vertices(
            &decos,
            atlas.atlas_width,
            atlas.atlas_height,
        ));
        append_marker_vertices(&mut verts, markers, atlas, dw as f32, dh as f32);

        if verts.len() > self.vertex_capacity {
            let new_cap = verts.len().next_power_of_two();
            self.vertex_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("magma-surface-vertices"),
                size: (new_cap * VERTEX_STRIDE) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertex_capacity = new_cap;
        }

        let uniforms = [pw as f32, ph as f32, 0.0_f32, 0.0_f32];
        self.queue
            .write_buffer(&self.uniform_buf, 0, f32_slice_as_bytes(&uniforms));
        if !verts.is_empty() {
            self.queue
                .write_buffer(&self.vertex_buf, 0, verts_as_bytes(&verts));
        }

        let (target_view, target_texture) = {
            let target = self.ensure_target(slot, pw, ph);
            (target.view.clone(), target.texture.clone())
        };
        let bind_group = self.bind_group.as_ref()?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("magma-surface-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("magma-surface-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0] as f64,
                            g: clear[1] as f64,
                            b: clear[2] as f64,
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
            if !verts.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, bind_group, &[]);
                pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
                pass.draw(0..verts.len() as u32, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));

        let image = slint::Image::try_from(target_texture).ok()?;
        Some((image, pw, ph))
    }
}

/// Crop an atlas cell UV to its centered square so procedural markers
/// (baked at `min(cell_w, cell_h)` inside a rectangular cell) keep a 1:1
/// aspect ratio when drawn onto a square quad.
fn marker_uv_square(
    uv: &kernel::render::gpu_atlas::GlyphUv,
    atlas_w: u32,
    atlas_h: u32,
) -> (f32, f32, f32, f32) {
    let aw = atlas_w.max(1) as f32;
    let ah = atlas_h.max(1) as f32;
    let (ux0, ux1, uy0, uy1) = if uv.h > uv.w {
        let pad = (uv.h - uv.w) as f32 * 0.5;
        (
            uv.x as f32,
            (uv.x + uv.w) as f32,
            uv.y as f32 + pad,
            (uv.y + uv.h) as f32 - pad,
        )
    } else if uv.w > uv.h {
        let pad = (uv.w - uv.h) as f32 * 0.5;
        (
            uv.x as f32 + pad,
            (uv.x + uv.w) as f32 - pad,
            uv.y as f32,
            (uv.y + uv.h) as f32,
        )
    } else {
        (
            uv.x as f32,
            (uv.x + uv.w) as f32,
            uv.y as f32,
            (uv.y + uv.h) as f32,
        )
    };
    (ux0 / aw, ux1 / aw, uy0 / ah, uy1 / ah)
}

fn append_marker_vertices(
    verts: &mut Vec<[f32; 8]>,
    markers: &[GutterMarker],
    atlas: &GpuGlyphAtlas,
    dw: f32,
    dh: f32,
) {
    for m in markers {
        let Some(uv) = atlas.uv_for(m.ch, false) else {
            continue;
        };
        let (u0, u1, v0, v1) = marker_uv_square(&uv, atlas.atlas_width, atlas.atlas_height);
        let scale = crate::pane::markers::marker_scale(m.ch, m.hovered);
        let size = (dh * scale).max(dw);
        let cx = (m.x as f32 + m.span.max(1) as f32 * 0.5) * dw;
        let cy = (m.y as f32 + 0.5) * dh;
        let x0 = cx - size * 0.5;
        let y0 = cy - size * 0.5;
        let x1 = x0 + size;
        let y1 = y0 + size;
        let r = m.rgb.0 as f32 / 255.0;
        let g = m.rgb.1 as f32 / 255.0;
        let b = m.rgb.2 as f32 / 255.0;
        let a = 1.0;
        verts.push([x0, y0, u0, v0, r, g, b, a]);
        verts.push([x0, y1, u0, v1, r, g, b, a]);
        verts.push([x1, y0, u1, v0, r, g, b, a]);
        verts.push([x0, y1, u0, v1, r, g, b, a]);
        verts.push([x1, y1, u1, v1, r, g, b, a]);
        verts.push([x1, y0, u1, v0, r, g, b, a]);
    }
}

fn f32_slice_as_bytes(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

fn verts_as_bytes(data: &[[f32; 8]]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

/// Compute `(y0, dirty_h, byte_start, byte_end)` for an inclusive cell-row
/// range on a `pw × ph` RGBA8 surface so GPU sub-uploads touch only the
/// damaged horizontal band.
pub(crate) fn dirty_band_rect(
    pw: u32,
    ph: u32,
    start_row: u16,
    end_row: u16,
    row_h: u32,
) -> Option<(u32, u32, usize, usize)> {
    if pw == 0 || ph == 0 || row_h == 0 || start_row > end_row {
        return None;
    }
    let y0 = (start_row as u32).saturating_mul(row_h).min(ph);
    let y1 = ((end_row as u32).saturating_add(1))
        .saturating_mul(row_h)
        .min(ph);
    if y1 <= y0 {
        return None;
    }
    let dirty_h = y1 - y0;
    let stride = (pw as usize) * 4;
    let byte_start = (y0 as usize) * stride;
    let byte_end = (y1 as usize) * stride;
    Some((y0, dirty_h, byte_start, byte_end))
}

impl WgpuSurfaceRenderer {
    /// Sub-upload only the damaged row band from a CPU RGBA8 buffer into the
    /// offscreen `wgpu::Texture` and return the zero-copy `slint::Image`.
    #[allow(dead_code)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn upload_dirty_rows(
        &mut self,
        slot: TargetSlot,
        full_rgba: &[u8],
        pw: u32,
        ph: u32,
        start_row: u16,
        end_row: u16,
        row_h: u32,
    ) -> Option<slint::Image> {
        let (y0, dirty_h, byte_start, byte_end) = dirty_band_rect(pw, ph, start_row, end_row, row_h)?;
        if byte_end > full_rgba.len() {
            return None;
        }
        let texture = self.ensure_target(slot, pw, ph).texture.clone();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: y0, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &full_rgba[byte_start..byte_end],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pw * 4),
                rows_per_image: Some(dirty_h),
            },
            wgpu::Extent3d {
                width: pw,
                height: dirty_h,
                depth_or_array_layers: 1,
            },
        );
        slint::Image::try_from(texture).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::render::gpu_atlas::GlyphUv;

    #[test]
    fn target_ring_alternates_slots_between_frames() {
        let mut ring = TargetRing::new();
        assert_eq!(ring.take_slot_index(), 0);
        assert_eq!(ring.take_slot_index(), 1);
        assert_eq!(ring.take_slot_index(), 0);
        assert_eq!(ring.take_slot_index(), 1);
    }

    #[test]
    fn dirty_band_rect_maps_rows_to_exact_rgba_slice() {
        let (y0, h, b0, b1) = dirty_band_rect(100, 400, 2, 3, 20).expect("band");
        assert_eq!(y0, 40);
        assert_eq!(h, 40);
        assert_eq!(b0, 40 * 100 * 4);
        assert_eq!(b1, 80 * 100 * 4);
        assert!(dirty_band_rect(100, 400, 5, 2, 20).is_none());
    }

    #[test]
    fn marker_uv_square_crops_tall_cell_to_square() {
        let uv = GlyphUv {
            x: 18,
            y: 36,
            w: 18,
            h: 36,
        };
        let (u0, u1, v0, v1) = marker_uv_square(&uv, 360, 360);
        let px_w = (u1 - u0) * 360.0;
        let px_h = (v1 - v0) * 360.0;
        assert!((px_w - 18.0).abs() < 1e-4, "expected 18px wide, got {px_w}");
        assert!((px_h - 18.0).abs() < 1e-4, "expected 18px tall, got {px_h}");
        assert!((v0 * 360.0 - 45.0).abs() < 1e-4, "v0 must be centered");
    }
}
