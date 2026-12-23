//! Phụ kiện AR 3D: dựng lưới, vật liệu PBR, che khuất bởi đầu thật, ánh sáng lấy từ khung hình.
//! Chủ sở hữu: Codex (AR 3D). Giao diện công khai dưới đây là hợp đồng với `engine.rs` - giữ nguyên chữ ký.
use crate::ai::N_PTS;
use wgpu::*;

/// Một khuôn mặt trong toạ độ HIỂN THỊ (đã lật gương, đã chỉnh dáng), đơn vị điểm ảnh của ảnh ra.
pub struct Head<'a> {
    pub id: u32,
    pub pts: &'a [[f32; 2]; N_PTS],
    /// Cùng đơn vị với pts, nhỏ hơn = gần camera hơn.
    pub z: &'a [f32; N_PTS],
    /// Hiện dần / ẩn dần 0..1.
    pub fade: f32,
    /// Ảnh đang lật gương => thứ tự điểm trái/phải (và chiều tam giác) bị đảo.
    pub mirrored: bool,
}

pub struct Input<'a> {
    /// Cỡ ảnh ra (px).
    pub size: [u32; 2],
    pub heads: &'a [Head<'a>],
    /// id trong assets/ar/index.json.
    pub item: &'a str,
    /// Ảnh đã làm đẹp TRƯỚC khi vẽ AR (Rgba8Unorm, sRGB trong giá trị), dùng làm môi trường/khúc xạ/ước lượng sáng.
    pub scene: &'a TextureView,
    /// Nửa độ phân giải, Rgba8Unorm: R = da, G = tóc, B = người, A = da mặt. Đã ở toạ độ hiển thị.
    pub mask: &'a TextureView,
    /// Giây, cho chuyển động nhẹ (lấp lánh, đung đưa).
    pub time: f32,
    /// Mô hình tải từ thư viện hiệu ứng. Có thì vẽ mô hình này thay cho `item`.
    pub model: Option<&'a std::sync::Arc<Model3d>>,
}

/// Cách đeo: quyết định khối che khuất (đầu, tóc) và cách hoà với tóc.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fit {
    /// Như kính có sẵn: gọng khuất sau tóc, tai.
    Glasses,
    /// Như mũ, vương miện: vành trước tóc, phần sau khuất sau đầu.
    Hat,
    /// Như tai mèo, băng đô: chân cắm vào tóc.
    Headband,
    /// Lơ lửng, tự phát sáng như vòng thiên thần.
    Halo,
    /// Gắn trên da mặt (mũi, má), chỉ bị khuất khi quay đầu.
    #[default]
    Face,
}

/// Mô hình GLB đã kiểm tra và dựng xong lưới, sẵn sàng đưa lên GPU.
pub struct Model3d {
    mesh: Mesh,
    fit: Fit,
    transparent: u32,
}
impl Model3d {
    /// Parse the embedded, static triangle scene without accessing external resources.
    pub fn load(glb: &[u8], fit: Fit) -> anyhow::Result<Self> {
        glb::load(glb, fit)
    }
}
mod glb;
use std::sync::{Arc, Weak};
mod mesh;
mod pose;
use mesh::{Mesh, Vertex};
#[doc(hidden)]
pub use pose::V;
use pose::{Pose, point};
use wgpu::util::DeviceExt;

const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth16Unorm;
const SHADOW: TextureFormat = TextureFormat::R8Unorm;
const MAX: usize = crate::ai::MAX_FACES;
const SHELLS: usize = 16;
const OUTER: [usize; 36] = [
    10, 338, 297, 332, 284, 251, 389, 356, 454, 323, 361, 288, 397, 365, 379, 378, 400, 377, 152, 148, 176, 149, 150, 136, 172, 58,
    132, 93, 234, 127, 162, 21, 54, 103, 67, 109,
];
const INNER: [usize; 36] = [
    9, 336, 296, 334, 293, 300, 263, 359, 346, 280, 425, 266, 291, 375, 321, 405, 314, 17, 17, 17, 84, 181, 91, 146, 61, 36, 205,
    50, 117, 130, 33, 70, 63, 105, 66, 107,
];
const NOSE: [usize; 12] = [168, 413, 351, 419, 358, 327, 2, 98, 129, 196, 122, 189];
const FACE_LEN: usize = OUTER.len() * 9 + NOSE.len() * 3;
fn face(vertices: &mut Vec<Vertex>, h: &Head, p: Pose) {
    let at = |i| mesh::measured((point(h, i) - p.o) * (1. / p.w) + pose::Z * 0.022);
    for i in 0..OUTER.len() {
        let j = (i + 1) % OUTER.len();
        let (a, b, c, d) = (at(OUTER[i]), at(OUTER[j]), at(INNER[i]), at(INNER[j]));
        vertices.extend([a, b, c, c, b, d, c, d, at(168)]);
    }
    for (i, &a) in NOSE.iter().enumerate() {
        vertices.extend([at(a), at(NOSE[(i + 1) % NOSE.len()]), at(1)]);
    }
}
struct Model {
    id: String,
    source: Option<Weak<Model3d>>,
    transparent: u32,
    v: Buffer,
    i: Buffer,
    skull: u32,
    fur: u32,
    count: u32,
    bounds: [V; 8],
}
impl Model {
    fn new(d: &Device, input: &Input) -> Self {
        let id = input.item;
        let builtin;
        let m = if let Some(model) = input.model {
            &model.mesh
        } else {
            builtin = Mesh::build(id);
            &builtin
        };
        let data = |usage, contents| d.create_buffer_init(&util::BufferInitDescriptor { label: Some(id), usage, contents });
        let mut lo = [2f32; 3];
        let mut hi = [-2f32; 3];
        for &i in &m.i[m.skull as usize..] {
            let a = m.v[i as usize].p.arr();
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(a[k]);
            }
        }
        let bounds = std::array::from_fn(|i| {
            let c = |k: usize| if i & (1usize << k) == 0 { lo[k] } else { hi[k] };
            V(c(0), c(1), c(2))
        });
        Self {
            id: id.to_owned(),
            source: input.model.map(Arc::downgrade),
            transparent: input.model.map_or(m.i.len() as u32, |model| model.transparent),
            v: data(BufferUsages::VERTEX, bytemuck::cast_slice(&m.v)),
            i: data(BufferUsages::INDEX, bytemuck::cast_slice(&m.i)),
            skull: m.skull,
            fur: m.fur,
            count: m.i.len() as u32,
            bounds,
        }
    }
}
fn texture(d: &Device, [width, height]: [u32; 2], format: TextureFormat, sample_count: u32) -> TextureView {
    d.create_texture(&TextureDescriptor {
        label: Some("AR"),
        size: Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT
            | if sample_count == 1 { TextureUsages::TEXTURE_BINDING } else { TextureUsages::empty() },
        view_formats: &[],
    })
    .create_view(&Default::default())
}
struct Layers {
    size: [u32; 2],
    msaa: TextureView,
    depth: TextureView,
    layer: TextureView,
    shadow: TextureView,
}
impl Layers {
    fn new(d: &Device, size: [u32; 2]) -> Self {
        Self {
            size,
            msaa: texture(d, size, COLOR, 4),
            depth: texture(d, size, DEPTH, 4),
            layer: texture(d, size, COLOR, 1),
            shadow: texture(d, size.map(|v| v.div_ceil(4)), SHADOW, 1),
        }
    }
}
struct Renderer {
    env: RenderPipeline,
    draw: RenderPipeline,
    blur: RenderPipeline,
    finish: RenderPipeline,
    room: TextureView,
    sampler: Sampler,
    globals: Buffer,
    instances: Buffer,
    faces: Buffer,
    vertices: Vec<Vertex>,
    model: Model,
    layers: Option<Layers>,
}
impl Renderer {
    fn new(d: &Device, input: &Input) -> Self {
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("AR"),
            source: ShaderSource::Wgsl(include_str!("ar3d.wgsl").into()),
        });
        const VERTEX: [VertexAttribute; 4] = vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Unorm8x4,3=>Uint8x4];
        const INSTANCE: [VertexAttribute; 5] = vertex_attr_array![4=>Float32x4,5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4];
        let layouts = [
            Some(VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: &VERTEX,
            }),
            Some(VertexBufferLayout { array_stride: 80, step_mode: VertexStepMode::Instance, attributes: &INSTANCE }),
        ];
        let pipe = |fs: &str, format, mesh: bool, blend: bool| {
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(fs),
                layout: None,
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some(if mesh { "model" } else { "screen" }),
                    compilation_options: Default::default(),
                    buffers: if mesh { &layouts } else { &[] },
                },
                primitive: PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: mesh.then_some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MultisampleState { count: if mesh { 4 } else { 1 }, ..Default::default() },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format,
                        blend: blend.then_some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let buf = |n, usage| {
            d.create_buffer(&BufferDescriptor {
                label: Some("AR"),
                size: n as u64,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            env: pipe("environment", COLOR, false, false),
            draw: pipe("shade", COLOR, true, true),
            blur: pipe("penumbra", SHADOW, false, false),
            finish: pipe("composite", COLOR, false, true),
            room: texture(d, [32, 18], COLOR, 1),
            sampler: d.create_sampler(&SamplerDescriptor {
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..Default::default()
            }),
            globals: buf(48, BufferUsages::UNIFORM),
            instances: buf(MAX * (SHELLS + 1) * 80, BufferUsages::VERTEX),
            faces: buf(MAX * FACE_LEN * size_of::<Vertex>(), BufferUsages::VERTEX),
            vertices: Vec::with_capacity(MAX * FACE_LEN),
            model: Model::new(d, input),
            layers: None,
        }
    }
    fn run(
        &mut self,
        d: &Device,
        q: &Queue,
        enc: &mut CommandEncoder,
        input: &Input,
        target: &TextureView,
        poses: &[(&Head, Pose)],
        thumbnail: bool,
    ) {
        let same = match (&self.model.source, input.model) {
            (Some(old), Some(new)) => old.as_ptr() == Arc::as_ptr(new),
            (None, None) => self.model.id == input.item,
            _ => false,
        };
        if !same {
            self.model = Model::new(d, input);
        }
        let fit = input.model.map(|m| m.fit).unwrap_or_else(|| match input.item {
            "angel-halo" => Fit::Halo,
            "cat-ears" | "bunny-ears" | "bear-ears" | "blossom-headband" | "reindeer-antlers" => Fit::Headband,
            "princess-crown" | "non-la" | "santa-hat" => Fit::Hat,
            s if s.ends_with("glasses") => Fit::Glasses,
            _ => Fit::Face,
        });
        let m = &self.model;
        let [w, h] = input.size.map(|i| i as f32);
        let mut lo = [w, h];
        let mut hi = [0f32; 2];
        let mut instances = [[[0f32; 4]; 5]; MAX * (SHELLS + 1)];
        let mut scale = 0.;
        self.vertices.clear();
        for (i, &(head, p)) in poses.iter().enumerate() {
            let lens = (p.w / (w.max(h) * 1.32)).min(0.105);
            let row = |v: V, a| [v.0, v.1, v.2, a];
            instances[i] = [
                row(p.axes[0], head.fade.min(1.)),
                row(p.axes[1], lens),
                row(p.axes[2], 0.),
                [p.o.0, p.o.1, p.w, 0.],
                row(p.nose, 0.),
            ];
            face(&mut self.vertices, head, p);
            scale += p.w;
            for v in m.bounds.into_iter().map(|v| p.rotate(v)).chain([p.nose]) {
                let k = p.w / (1. + v.2 * lens);
                for (j, x) in [p.o.0 + k * v.0, p.o.1 + k * v.1].into_iter().enumerate() {
                    let pad = p.w * if input.model.is_none() && input.item == "reindeer-antlers" { 0.21 } else { 0.114 } + 4.;
                    lo[j] = lo[j].min(x - pad);
                    hi[j] = hi[j].max(x + pad);
                }
            }
        }
        scale /= poses.len() as f32;
        let start = lo.map(|x| x.max(0.).floor() as u32);
        let end = [hi[0].min(w).ceil() as u32, hi[1].min(h).ceil() as u32];
        if start[0] >= end[0] || start[1] >= end[1] {
            return;
        }
        // Keep one bucket of slack on shrink to avoid reallocating as a face
        // oscillates across a 128-pixel boundary.
        let size = std::array::from_fn(|j| {
            let needed = (end[j] - start[j]).next_multiple_of(128).min(input.size[j]);
            self.layers
                .as_ref()
                .map(|l| l.size[j])
                .filter(|&s| s <= input.size[j] && s >= needed && s - needed <= 128)
                .unwrap_or(needed)
        });
        if self.layers.as_ref().is_none_or(|l| l.size != size) {
            self.layers = Some(Layers::new(d, size))
        }
        let l = self.layers.as_ref().unwrap();
        let [x, y] = [start[0].min(input.size[0] - size[0]), start[1].min(input.size[1] - size[1])];
        let [sw, sh] = size.map(|i| i as f32);
        let params = [
            x as f32,
            y as f32,
            sw,
            sh,
            w,
            h,
            scale,
            if input.time.is_finite() { input.time } else { 0. },
            if fit == Fit::Halo { 1. } else { 0. },
            if !thumbnail && fit == Fit::Headband { 1. } else { 0. },
            if !thumbnail && fit == Fit::Glasses { 1. } else { 0. },
            if !thumbnail && fit == Fit::Hat { 1. } else { 0. },
        ];
        q.write_buffer(&self.globals, 0, bytemuck::cast_slice(&params));
        // Draw shells from the roots to the tips with one instanced draw.
        let mut count = poses.len();
        if m.fur < m.transparent {
            for layer in 1..=SHELLS {
                for face in 0..poses.len() {
                    instances[count] = instances[face];
                    instances[count][2][3] = layer as f32 / SHELLS as f32;
                    count += 1;
                }
            }
        }
        q.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances[..count]));
        q.write_buffer(&self.faces, 0, bytemuck::cast_slice(&self.vertices));
        let group = |p: &RenderPipeline, textures: &[(u32, &TextureView)]| {
            let mut entries = vec![
                BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.sampler) },
            ];
            for &(binding, t) in textures {
                entries.push(BindGroupEntry { binding, resource: BindingResource::TextureView(t) });
            }
            d.create_bind_group(&BindGroupDescriptor { label: Some("AR"), layout: &p.get_bind_group_layout(0), entries: &entries })
        };
        let screen =
            |enc: &mut CommandEncoder, p: &RenderPipeline, out: &TextureView, images: &[(u32, &TextureView)], last: bool| {
                let bg = group(p, images);
                let att = RenderPassColorAttachment {
                    view: out,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: if last { LoadOp::Load } else { LoadOp::Clear(Color::TRANSPARENT) },
                        store: StoreOp::Store,
                    },
                };
                let mut pass =
                    enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(att)], ..Default::default() });
                pass.set_pipeline(p);
                pass.set_bind_group(0, &bg, &[]);
                if last {
                    pass.set_viewport(x as f32, y as f32, sw, sh, 0., 1.);
                }
                pass.draw(0..3, 0..1);
            };
        screen(enc, &self.env, &self.room, &[(2, input.scene)], false);
        {
            let bg = group(&self.draw, &[(3, input.mask), (4, &self.room)]);
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &l.msaa,
                    depth_slice: None,
                    resolve_target: Some(&l.layer),
                    ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &l.depth,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.draw);
            pass.set_bind_group(0, &bg, &[]);
            pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_vertex_buffer(0, self.faces.slice(..));
            let n = poses.len() as u32;
            if !thumbnail {
                for i in 0..n {
                    pass.draw(i * FACE_LEN as u32..(i + 1) * FACE_LEN as u32, i..i + 1);
                }
            }
            pass.set_vertex_buffer(0, m.v.slice(..));
            pass.set_index_buffer(m.i.slice(..), IndexFormat::Uint32);
            if !thumbnail {
                pass.draw_indexed(0..m.skull, 0, 0..n);
            }
            if m.skull < m.transparent {
                pass.draw_indexed(m.skull..m.transparent, 0, 0..n);
            }
            if m.fur < m.transparent {
                pass.draw_indexed(m.fur..m.transparent, 0, n..count as u32);
            }
            if m.transparent < m.count {
                pass.draw_indexed(m.transparent..m.count, 0, 0..n);
            }
        }
        screen(enc, &self.blur, &l.shadow, &[(5, &l.layer)], false);
        screen(enc, &self.finish, target, &[(3, input.mask), (5, &l.layer), (6, &l.shadow)], true);
    }
}

pub struct Ar3d {
    renderer: Option<Renderer>,
    history: Vec<(u32, bool, Pose)>,
    last_time: f32,
    size: [u32; 2],
}
impl Ar3d {
    pub fn new(_dev: &Device, _queue: &Queue) -> Self {
        Self { renderer: None, history: Vec::new(), last_time: 0., size: [0; 2] }
    }
    pub fn has(item: &str) -> bool {
        matches!(
            item,
            "heart-glasses"
                | "sunglasses"
                | "round-glasses"
                | "princess-crown"
                | "santa-hat"
                | "reindeer-antlers"
                | "blossom-headband"
                | "non-la"
                | "angel-halo"
                | "cat-ears"
                | "bunny-ears"
                | "bear-ears"
        )
    }
    /// Record only. The engine owns submission and the original scene.
    pub fn render(&mut self, dev: &Device, queue: &Queue, enc: &mut CommandEncoder, input: &Input, target: &TextureView) {
        if (input.model.is_none() && !Self::has(input.item)) || input.size.contains(&0) || input.heads.is_empty() {
            return;
        }
        let dt = input.time - self.last_time;
        let continuous = input.size == self.size && dt > 0. && dt < 0.18;
        let poses: Vec<_> = input
            .heads
            .iter()
            .filter_map(|h| {
                let mut p = Pose::fit(h)?;
                if continuous && let Some((_, _, prev)) = self.history.iter().find(|(id, m, _)| *id == h.id && *m == h.mirrored) {
                    p.smooth(*prev)
                }
                Some((h, p))
            })
            .take(MAX)
            .collect();
        if poses.is_empty() {
            return;
        }
        self.last_time = input.time;
        self.size = input.size;
        self.history.clear();
        self.history.extend(poses.iter().map(|(h, p)| (h.id, h.mirrored, *p)));
        self.renderer.get_or_insert_with(|| Renderer::new(dev, input)).run(dev, queue, enc, input, target, &poses, false);
    }
    pub fn release(&mut self) {
        if self.renderer.as_ref().is_some_and(|r| r.model.source.is_some()) {
            self.renderer = None;
        } else if let Some(r) = &mut self.renderer {
            r.layers = None;
        }
        self.history.clear();
    }
}

/// Studio view for library thumbnails. Use the real AR passes, with no face
/// occlusion, hair or skin. The target must be transparent and square.
#[doc(hidden)]
pub fn thumbnail(d: &Device, q: &Queue, enc: &mut CommandEncoder, model: &Arc<Model3d>, to: &TextureView, size: u32) {
    let room = texture(d, [1, 1], COLOR, 1);
    let mask = texture(d, [1, 1], COLOR, 1);
    for (view, color) in
        [(&room, Color { r: 0.62, g: 0.61, b: 0.65, a: 1. }), (&mask, Color::TRANSPARENT), (to, Color::TRANSPARENT)]
    {
        enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(color), store: StoreOp::Store },
            })],
            ..Default::default()
        });
    }
    let input = Input { size: [size; 2], heads: &[], item: "thumb", scene: &room, mask: &mask, time: 1., model: Some(model) };
    let (s, c) = (0.39f32).sin_cos();
    let (h, w) = (if model.fit == Fit::Halo { 0.44f32 } else { 0.25f32 }).sin_cos();
    let x = V(c, h * s, -w * s);
    let y = V(0., w, h);
    let mut p = Pose { o: V::default(), axes: [x, y, x.cross(y)], w: 1., nose: V::default() };
    // The lens saturates at 0.105 for a subject filling the square.
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for &i in &model.mesh.i[model.mesh.skull as usize..] {
        let v = p.rotate(model.mesh.v[i as usize].p);
        for (j, a) in [v.0, v.1].into_iter().enumerate() {
            let u = a / (1. + v.2 * 0.105);
            lo[j] = lo[j].min(u);
            hi[j] = hi[j].max(u);
        }
    }
    let margin = if model.mesh.fur < model.transparent { 0.09 } else { 0. };
    p.w = size as f32 * 0.91 / ((hi[0] - lo[0]).max(hi[1] - lo[1]) + margin).max(0.001);
    let center = |j: usize| (size as f32 - (lo[j] + hi[j]) * p.w) * 0.5;
    p.o = V(center(0), center(1), 0.);
    let head = Head { id: 0, pts: &[[0.; 2]; N_PTS], z: &[0.; N_PTS], fade: 1., mirrored: false };
    Renderer::new(d, &input).run(d, q, enc, &input, to, &[(&head, p)], true);
}
