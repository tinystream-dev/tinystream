// SPDX-License-Identifier: AGPL-3.0-or-later

//! Liquid glass: up to [`MOST`] rounded boxes melted into one shape that bends what's already
//! drawn behind it. Like [`Backdrop`](super::backdrop::Backdrop), it reads the frame back, so it
//! draws nothing where that can't be done.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use iced_core::{Color, Point, Rectangle, Size};
use iced_wgpu::graphics::Viewport;
use iced_wgpu::primitive::{self, Primitive};
use iced_wgpu::wgpu;

use super::backdrop::{self, Frame};

/// How many boxes one piece of glass can melt together.
pub const MOST: usize = 8;

/// One rounded box, relative to where the glass is drawn, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blob {
    pub bounds: Rectangle,
    pub radius: f32,
    /// 0 sitting, 1 lifted: lifted glass is clearer, magnifies more and has a wider rim.
    pub lift: f32,
    /// How much taller than wide it shows what's behind (1 as it is), as it's squeezed.
    pub stretch: f32,
    /// How far its corners smooth into its sides, as a squircle's do (0 for round corners).
    pub smoothing: f32,
}

impl Blob {
    /// A sitting box with corners of `radius`.
    pub fn new(bounds: Rectangle, radius: f32) -> Self {
        Self { bounds, radius, lift: 0.0, stretch: 1.0, smoothing: 0.0 }
    }

    pub fn lift(self, lift: f32) -> Self {
        Self { lift, ..self }
    }

    pub fn stretch(self, stretch: f32) -> Self {
        Self { stretch, ..self }
    }

    pub fn smoothing(self, smoothing: f32) -> Self {
        Self { smoothing, ..self }
    }
}

/// How the glass looks, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// How far apart boxes start melting together.
    pub merge: f32,
    /// How wide the rim that bends light is.
    pub bezel: f32,
    /// How strongly the rim bends (1 is glass).
    pub refraction: f32,
    /// How far apart the rim splits colours, as a share of its bend.
    pub dispersion: f32,
    /// The CSS blur radius of what shows through; 0 is clear glass.
    pub blur: f32,
    pub saturate: f32,
    pub tint: Color,
    /// How bright the rim catches the light.
    pub light: f32,
    /// How dark the shadow under it is.
    pub shadow: f32,
    /// Shows what's behind a little bigger (above 1) around the middle.
    pub zoom: f32,
    /// Whether the rim shows what's just past the edge; otherwise it only bends what's under it.
    pub beyond: bool,
}

impl From<super::theme::Material> for Material {
    fn from(m: super::theme::Material) -> Self {
        Self {
            merge: 0.0,
            bezel: m.bezel,
            refraction: 1.0,
            dispersion: m.dispersion,
            blur: m.blur,
            saturate: m.saturate,
            tint: m.tint,
            light: m.light,
            shadow: m.shadow,
            zoom: 1.0,
            beyond: true,
        }
    }
}

/// Starts a layer that what's drawn after glass goes in, so iced never merges it into the glass's
/// layer: inside one layer, glass is drawn last, over everything else in it.
pub fn seal(renderer: &mut iced_widget::Renderer, clip: Rectangle) {
    use iced_core::Renderer as _;
    renderer.with_layer(clip, |renderer| {
        renderer.fill_quad(
            iced_core::renderer::Quad {
                bounds: Rectangle::new(clip.position(), Size::new(1.0, 1.0)),
                ..iced_core::renderer::Quad::default()
            },
            Color::TRANSPARENT,
        );
    });
}

/// Draws `glass` over `bounds` in a layer of its own clipped to `clip`, sealed so that nothing
/// drawn after it ends up under it.
pub fn draw(renderer: &mut iced_widget::Renderer, clip: Rectangle, bounds: Rectangle, glass: Liquid) {
    use iced_core::Renderer as _;
    use iced_wgpu::primitive::Renderer as _;
    renderer.with_layer(clip, |renderer| renderer.draw_primitive(bounds, glass));
    seal(renderer, clip);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Liquid {
    blobs: Vec<Blob>,
    material: Material,
    opacity: f32,
    /// The pointer, relative to where the glass is drawn: its light leans that way.
    pointer: Option<Point>,
    /// What it may bend, relative to where it's drawn.
    within: Option<Rectangle>,
    /// The size its boxes were laid out in, when it can be drawn at another.
    laid_out: Option<Size>,
    /// Tells this frame's glass apart between preparing and rendering it.
    id: u64,
}

static NEXT: AtomicU64 = AtomicU64::new(0);

impl Liquid {
    /// How far the shadow reaches past the boxes, in logical pixels: draw the glass over its boxes
    /// grown by this much.
    pub const SHADOW: f32 = 24.0;

    pub fn new(blobs: impl IntoIterator<Item = Blob>, material: Material, pointer: Option<Point>) -> Self {
        Self {
            blobs: blobs.into_iter().take(MOST).collect(),
            material,
            opacity: 1.0,
            pointer,
            within: None,
            laid_out: None,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Fade the glass and its bridge as the menu collapses into the trigger.
    pub fn morph(mut self, opened: f32) -> Self {
        self.opacity = (opened / 0.3).clamp(0.0, 1.0);
        self.material.merge = 20.0 * self.opacity;
        self
    }

    /// Bends only what's inside `within`, relative to where it's drawn, as when it's clipped to
    /// it: past it, the pixels at its edge are drawn out instead of what's outside.
    pub fn within(mut self, within: Rectangle) -> Self {
        self.within = Some(within);
        self
    }

    /// Its boxes were laid out for drawing it at `size`: drawn bigger or smaller, as when it's
    /// scaled, everything in it is scaled to fit.
    pub fn laid_out(mut self, size: Size) -> Self {
        self.laid_out = Some(size);
        self
    }
}

/// The uniform block `liquid.wgsl` reads, in its field order.
const PARAMS: usize = 104;

impl Primitive for Liquid {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let frame = backdrop::frame();
        let Some(frame) = frame.as_ref() else { return };
        if self.blobs.is_empty() {
            return;
        }
        let scale = viewport.scale_factor();
        let size = frame.texture.size();
        let (fw, fh) = (size.width as f32, size.height as f32);
        let m = self.material;

        let area = Rectangle {
            x: (bounds.x * scale).floor().max(0.0),
            y: (bounds.y * scale).floor().max(0.0),
            width: 0.0,
            height: 0.0,
        };
        let area = Rectangle {
            width: (((bounds.x + bounds.width) * scale).ceil().min(fw) - area.x).max(0.0),
            height: (((bounds.y + bounds.height) * scale).ceil().min(fh) - area.y).max(0.0),
            ..area
        };
        if area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        // Frame pixels per logical pixel of what's inside, which is scaled with the glass.
        let inner = scale * self.laid_out.filter(|size| size.width > 0.0).map_or(1.0, |size| bounds.width / size.width);
        let (left, top) = (bounds.x * scale, bounds.y * scale);
        // Only what's under the glass is read, not all of where it may draw (its shadow, or a
        // stage it's dragged around): with enough around it for the rim's bend, as far as lifted
        // glass reaches, melting boxes and the blur.
        let glass = self
            .blobs
            .iter()
            .map(|blob| {
                let b = blob.bounds;
                Rectangle {
                    x: left + b.x * inner,
                    y: top + b.y * inner,
                    width: b.width.max(0.0) * inner,
                    height: b.height.max(0.0) * inner,
                }
            })
            .reduce(|a, b| a.union(&b))
            .unwrap_or(area);
        let sigma = m.blur / 2.0 * scale;
        let down = (sigma / 3.0).floor().clamp(1.0, 8.0);
        let margin =
            (m.bezel * 1.35 * 1.6 * m.refraction.max(0.0) * scale + m.merge * inner + sigma * 3.0).ceil() + 2.0;
        let x0 = (glass.x.max(area.x) - margin).floor().max(0.0);
        let y0 = (glass.y.max(area.y) - margin).floor().max(0.0);
        let x1 = ((glass.x + glass.width).min(area.x + area.width) + margin).ceil().min(fw);
        let y1 = ((glass.y + glass.height).min(area.y + area.height) + margin).ceil().min(fh);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let region = [x0, y0, x1 - x0, y1 - y0];
        // Clear glass never reads the blur's scratch textures, so they stay a texel.
        let texels = if sigma > 0.0 {
            (((x1 - x0) / down).ceil().max(1.0) as u32, ((y1 - y0) / down).ceil().max(1.0) as u32)
        } else {
            (1, 1)
        };

        let index = pipeline.prepared.len();
        pipeline.prepared.insert(self.id, index);
        if pipeline.slots.len() <= index {
            pipeline.slots.push(Slot::new(device));
        }
        let slot = &mut pipeline.slots[index];
        slot.copy = [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32];
        slot.frosted = sigma > 0.0;
        slot.resize(device, frame, texels, &pipeline.layout, &pipeline.sampler);

        let pointer = self.pointer.map_or([0.0, 0.0, 0.0], |p| [left + p.x * inner, top + p.y * inner, 0.6]);
        let mut values = [0.0f32; PARAMS];
        values[..24].copy_from_slice(&[
            region[0],
            region[1],
            region[2],
            region[3],
            area.x,
            area.y,
            area.width,
            area.height,
            fw,
            fh,
            down,
            (down / 2.0).ceil(),
            0.0,
            0.0,
            self.blobs.len() as f32,
            m.merge * inner,
            m.bezel * inner,
            m.refraction,
            m.dispersion,
            if slot.frosted { 1.0 } else { 0.0 },
            m.saturate,
            m.light,
            m.shadow,
            m.zoom,
        ]);
        values[24..28].copy_from_slice(&[m.tint.r, m.tint.g, m.tint.b, m.tint.a]);
        values[28..32].copy_from_slice(&[pointer[0], pointer[1], pointer[2], scale]);
        for (i, blob) in self.blobs.iter().enumerate() {
            let b = blob.bounds;
            let (width, height) = (b.width.max(0.0) * inner, b.height.max(0.0) * inner);
            let (corner, exponent) = backdrop::corner(width, height, blob.radius * inner, blob.smoothing);
            values[32 + i * 4..36 + i * 4].copy_from_slice(&[left + b.x * inner, top + b.y * inner, width, height]);
            values[64 + i * 4..68 + i * 4].copy_from_slice(&[corner, exponent, blob.lift, blob.stretch]);
        }
        values[96] = if m.beyond { 1.0 } else { 0.0 };
        values[97] = self.opacity;
        values[100..104].copy_from_slice(&self.within.map_or([0.0, 0.0, fw, fh], |r| {
            let (x, y) = (left + r.x * inner, top + r.y * inner);
            [x, y, x + r.width * inner, y + r.height * inner]
        }));
        let blur = sigma / down;
        for (buffer, (sigma, vertical)) in slot.params.iter().zip([(0.0, 0.0), (blur, 0.0), (blur, 1.0)]) {
            values[12] = sigma;
            values[13] = vertical;
            queue.write_buffer(buffer, 0, &bytes(&values));
        }
    }

    fn render(
        &self,
        pipeline: &Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        let Some(slot) = pipeline.prepared.get(&self.id).and_then(|&i| pipeline.slots.get(i)) else { return };
        let (Some(groups), Some(sharp)) = (&slot.groups, &slot.sharp) else { return };
        let frame = backdrop::frame();
        let Some(frame) = frame.as_ref() else { return };
        let [x, y, width, height] = slot.copy;
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &frame.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            sharp.as_image_copy(),
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );

        let timing = crate::gpu_time::span("liquid");
        let pass = |encoder: &mut wgpu::CommandEncoder,
                    view: &wgpu::TextureView,
                    pipeline: &wgpu::RenderPipeline,
                    group: &wgpu::BindGroup,
                    first: bool| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Cobia liquid"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timing.as_ref().and_then(|timing| timing.writes(first, false)),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        if slot.frosted {
            let [a, b] = &slot.views;
            pass(encoder, a, &pipeline.down, &groups.down, true);
            pass(encoder, b, &pipeline.blur, &groups.horizontal, false);
            pass(encoder, a, &pipeline.blur, &groups.vertical, false);
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Cobia liquid glass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: timing.as_ref().and_then(|timing| timing.writes(!slot.frosted, true)),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_scissor_rect(clip_bounds.x, clip_bounds.y, clip_bounds.width, clip_bounds.height);
        pass.set_pipeline(&pipeline.glass);
        pass.set_bind_group(0, &groups.glass, &[]);
        pass.draw(0..6, 0..1);
    }
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

struct Groups {
    down: wgpu::BindGroup,
    horizontal: wgpu::BindGroup,
    vertical: wgpu::BindGroup,
    glass: wgpu::BindGroup,
}

/// What one piece of glass needs from frame to frame: a sharp copy of what's behind it, two
/// scratch textures to blur it in, and its bind groups.
struct Slot {
    /// The part of the frame copied: x, y, width, height.
    copy: [u32; 4],
    frosted: bool,
    size: (u32, u32),
    texels: (u32, u32),
    generation: u64,
    sharp: Option<wgpu::Texture>,
    views: [wgpu::TextureView; 2],
    params: [wgpu::Buffer; 3],
    groups: Option<Groups>,
}

impl Slot {
    fn new(device: &wgpu::Device) -> Self {
        let params = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Cobia liquid params"),
                size: (PARAMS * 4) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        Self {
            copy: [0; 4],
            frosted: false,
            size: (0, 0),
            texels: (0, 0),
            generation: 0,
            sharp: None,
            views: std::array::from_fn(|_| scratch(device, (1, 1))),
            params,
            groups: None,
        }
    }

    fn resize(
        &mut self,
        device: &wgpu::Device,
        frame: &Frame,
        texels: (u32, u32),
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
    ) {
        let size = (self.copy[2].max(1), self.copy[3].max(1));
        if self.size == size && self.texels == texels && self.generation == frame.generation && self.groups.is_some() {
            return;
        }
        if self.size != size || self.generation != frame.generation || self.sharp.is_none() {
            self.sharp = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Cobia liquid behind"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: frame.texture.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }));
            self.size = size;
        }
        if self.texels != texels {
            self.views = std::array::from_fn(|_| scratch(device, texels));
            self.texels = texels;
        }
        self.generation = frame.generation;
        let sharp = self.sharp.as_ref().expect("a copy").create_view(&Default::default());
        let group = |params: &wgpu::Buffer, source: &wgpu::TextureView, blurred: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Cobia liquid"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(source) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(blurred) },
                ],
            })
        };
        let [first, horizontal, vertical] = &self.params;
        let [a, b] = &self.views;
        self.groups = Some(Groups {
            down: group(first, &frame.view, b),
            horizontal: group(horizontal, a, a),
            vertical: group(vertical, b, b),
            glass: group(first, &sharp, a),
        });
    }
}

fn scratch(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Cobia liquid scratch"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

pub struct Pipeline {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    down: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    slots: Vec<Slot>,
    /// Which slot each piece of glass drawn this frame has.
    prepared: HashMap<u64, usize>,
}

impl primitive::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Cobia liquid"),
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
                texture(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(3),
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Cobia liquid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("liquid.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Cobia liquid"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let render = |vertex: &str, fragment: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Cobia liquid"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            down: render("full_vs", "down_fs", wgpu::TextureFormat::Rgba8Unorm, None),
            blur: render("full_vs", "blur_fs", wgpu::TextureFormat::Rgba8Unorm, None),
            glass: render("glass_vs", "glass_fs", format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            layout,
            sampler,
            slots: Vec::new(),
            prepared: HashMap::new(),
        }
    }

    fn trim(&mut self) {
        self.slots.truncate(self.prepared.len());
        self.prepared.clear();
    }
}
