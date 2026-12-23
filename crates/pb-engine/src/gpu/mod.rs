//! Chuỗi render làm đẹp trên GPU. Mọi texture trung gian được cấp một lần theo cỡ khung.
use crate::ai::Matte;
use crate::ar3d::{self, Ar3d, Head};
use crate::filters::{LUT_N, Look, oklab, to_linear};
use crate::frame::{Frame, PixelFormat};
use crate::geom::{self, ArVertex, FaceGeom, MAX_WARPS, MaskVertex};
use crate::params::{BG_COLORS, LIP_COLORS, P, Params};
use bytemuck::Zeroable;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
pub use wgpu;
use wgpu::*;

const F16: TextureFormat = TextureFormat::Rgba16Float;
const F32: TextureFormat = TextureFormat::Rgba32Float;
const U8: TextureFormat = TextureFormat::Rgba8Unorm;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    size: [f32; 4],
    src: [f32; 4],
    misc: [f32; 4],
    look: [f32; 4],
    lip: [f32; 4],
    bg: [f32; 4],
    fx: [f32; 4],
    foc: [[f32; 4]; 6],
    sty: [[f32; 4]; 6],
    wb: [f32; 4],
    back: [f32; 4],
    p: [[f32; 4]; 12],
    seg: [[f32; 4]; 12],
    mat: [[f32; 4]; 12],
    warp: [[f32; 8]; MAX_WARPS],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Blur {
    dir: [f32; 2],
    sigma: f32,
    sigma_b: f32,
}

/// Ảnh nền thay cho phông thật. Chỉ nằm trên GPU, dùng chung cho hình trực tiếp và ảnh chụp.
pub struct Backdrop {
    pub id: String,
    view: TextureView,
    w: f32,
    h: f32,
}
impl PartialEq for Backdrop {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id
    }
}

/// Tạo thiết bị GPU: ưu tiên card rời, DX12 (trình chiếu trễ thấp trên Windows), gợi ý tiết kiệm bộ nhớ.
#[derive(Clone)]
pub struct Gpu {
    pub instance: Instance,
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
}

impl Gpu {
    pub fn new() -> anyhow::Result<Self> {
        let backends = match std::env::var("PB_BACKEND").as_deref() {
            Ok("vulkan") => Backends::VULKAN,
            _ => Backends::DX12,
        };
        let try_backend = |b: Backends| -> anyhow::Result<Self> {
            let mut d = InstanceDescriptor::new_without_display_handle();
            d.backends = b;
            d.flags = InstanceFlags::empty();
            let instance = Instance::new(d);
            let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                ..Default::default()
            }))?;
            let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
                label: Some("pb"),
                // Đo giờ vẽ thật của card, để biết khi nào nên hạ cỡ hình xem trước.
                required_features: adapter.features() & Clock::NEEDS,
                required_limits: adapter.limits(),
                memory_hints: MemoryHints::MemoryUsage,
                ..Default::default()
            }))?;
            Ok(Self { instance, adapter, device, queue })
        };
        try_backend(backends).or_else(|_| try_backend(Backends::VULKAN | Backends::DX12))
    }

    /// Đưa ảnh nền lên GPU kèm các mức thu nhỏ (để không răng cưa khi thu nhỏ và làm mờ rẻ).
    pub fn backdrop(&self, id: String, img: image::RgbaImage) -> Backdrop {
        let (w, h) = img.dimensions();
        let levels = 32 - w.max(h).leading_zeros();
        let tex = self.device.create_texture(&TextureDescriptor {
            label: Some("backdrop"),
            size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: U8,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut level = img;
        for i in 0..levels {
            let (lw, lh) = ((w >> i).max(1), (h >> i).max(1));
            if i > 0 {
                level = image::imageops::thumbnail(&level, lw, lh);
            }
            self.queue.write_texture(
                TexelCopyTextureInfo { mip_level: i, ..tex.as_image_copy() },
                &level,
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lw * 4), rows_per_image: Some(lh) },
                Extent3d { width: lw, height: lh, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([]);
        Backdrop { id, view: tex.create_view(&Default::default()), w: w as f32, h: h as f32 }
    }
}

struct Tex {
    tex: Texture,
    view: TextureView,
}

fn make(dev: &Device, label: &str, w: u32, h: u32, format: TextureFormat, extra: TextureUsages) -> Tex {
    let tex = dev.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING | extra,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    Tex { tex, view }
}

/// Texture phụ thuộc cỡ khung.
struct Targets {
    w: u32,
    h: u32,
    base: [Tex; 2],
    half: Tex,
    mom: [Tex; 2],
    ab: [Tex; 4],
    mask: Tex,
    m: [Tex; 4],
    bg: [Tex; 2],
    low: [Tex; 2],
    glow: [Tex; 2],
    graded: Tex,
    scene: std::cell::OnceCell<Tex>,
    out: Vec<Tex>,
}

impl Targets {
    fn new(d: &Device, w: u32, h: u32) -> Self {
        let rt = TextureUsages::RENDER_ATTACHMENT;
        let t = |n: &str, div: u32, f| make(d, n, w.div_ceil(div), h.div_ceil(div), f, rt);
        Self {
            w,
            h,
            base: [t("base0", 1, F16), t("base1", 1, F16)],
            half: t("half", 2, F16),
            mom: [t("mom_a", 2, F32), t("mom_b", 2, F32)],
            ab: [t("ab_a", 2, F16), t("ab_b", 2, F16), t("ab_a2", 2, F16), t("ab_b2", 2, F16)],
            mask: t("mask", 2, U8),
            m: [t("m1", 2, U8), t("m2", 2, U8), t("m1b", 2, U8), t("m2b", 2, U8)],
            bg: [t("bg0", 2, F16), t("bg1", 2, F16)],
            low: [t("low0", 8, F16), t("low1", 8, F16)],
            glow: [t("glow0", 4, F16), t("glow1", 4, F16)],
            graded: t("graded", 1, F16),
            scene: Default::default(),
            out: Vec::new(),
        }
    }
}

struct Source {
    w: u32,
    h: u32,
    format: PixelFormat,
    a: Tex,
    uv: Option<Tex>,
}

#[derive(Clone)]
struct Pipes {
    convert: RenderPipeline,
    half: RenderPipeline,
    mom_h: RenderPipeline,
    mom_v: RenderPipeline,
    blur2_f16: RenderPipeline,
    blur2_u8: RenderPipeline,
    blur: RenderPipeline,
    mask: RenderPipeline,
    face: RenderPipeline,
    low: RenderPipeline,
    bg_pre: RenderPipeline,
    bokeh: RenderPipeline,
    bokeh2: RenderPipeline,
    glow: RenderPipeline,
    grade: RenderPipeline,
    fin: RenderPipeline,
    ar: RenderPipeline,
}

#[derive(Clone)]
pub struct ArSprite {
    view: TextureView,
}

/// Tâm mặt lúc tách lớp so với hiện tại, để dời mặt nạ theo chuyển động.
#[derive(Clone, Copy, Debug)]
pub struct SegMotion {
    pub now: [f32; 2],
    pub then: [f32; 2],
    pub scale: f32,
    pub radius: f32,
    pub fade: f32,
}

pub struct Job<'a> {
    pub frame: &'a Frame,
    /// Cỡ vẽ; nhỏ hơn khung thì hình ra nhỏ hơn. Toạ độ khuôn mặt và phụ kiện tính theo cỡ này.
    pub size: [u32; 2],
    pub faces: &'a [FaceGeom],
    /// Độ nét từng mặt (cùng thứ tự `faces`): 1 = người chính, 0 = mờ theo nền.
    pub focus: &'a [f32],
    pub params: &'a Params,
    pub look: &'a Look,
    pub look_strength: f32,
    pub lip_index: usize,
    pub bg_index: usize,
    /// Ảnh nền; có thì `bg_index` không dùng tới.
    pub backdrop: Option<&'a Backdrop>,
    pub mirror: bool,
    /// Có mặt nạ tách lớp hợp lệ cho cảnh này không.
    pub seg: bool,
    pub motion: &'a [SegMotion],
    /// Như `motion` nhưng cho lớp tách nền chất lượng cao (cập nhật ở nhịp khác).
    pub matte_motion: &'a [SegMotion],
    pub ar: &'a [(ArVertexRange, usize)],
    pub ar_vertices: &'a [ArVertex],
    pub sprites: &'a [ArSprite],
    /// Cảnh liền mạch với khung trước (được phép khử nhiễu theo thời gian).
    pub temporal: bool,
    pub seed: f32,
    /// Hệ số cân bằng trắng tự động (tuyến tính).
    pub wb: [f32; 3],
    /// false = bỏ hẳn son, má hồng, mày, khối.
    pub makeup: bool,
    pub ar3d: Option<Ar3dJob<'a>>,
}

pub struct Ar3dJob<'a> {
    pub item: &'a str,
    pub model: Option<&'a std::sync::Arc<ar3d::Model3d>>,
    pub heads: &'a [Head<'a>],
    pub time: f32,
}

impl<'a> Job<'a> {
    /// Giá trị mặc định cho mọi thứ ngoài khung hình, khuôn mặt, thông số.
    pub fn new(frame: &'a Frame, faces: &'a [FaceGeom], params: &'a Params) -> Self {
        Self {
            size: [frame.width, frame.height], frame, faces, params, focus: &[], look: crate::filters::find("none"), look_strength: 0.0, lip_index: 0, bg_index: 0, backdrop: None, mirror: false, seg: false, motion: &[], matte_motion: &[],
            ar: &[], ar_vertices: &[], sprites: &[], temporal: false, seed: 0.37, wb: [1.0; 3], makeup: true, ar3d: None,
        }
    }
}
pub type ArVertexRange = std::ops::Range<u32>;

pub struct Pipeline {
    dev: Device,
    queue: Queue,
    pipes: Pipes,
    smp: Sampler,
    ubo: Buffer,
    blurs: Vec<Buffer>,
    seg: Tex,
    /// Lớp tách nền chất lượng cao; None = dùng tạm kênh "người" của `seg`.
    matte: Option<(usize, usize, Tex)>,
    ar3d: Option<Ar3d>,
    lut: Texture,
    lut_view: TextureView,
    /// Bộ lọc đang nằm trong LUT (địa chỉ của `Look`).
    lut_of: usize,
    tg: Option<Targets>,
    src: Option<Source>,
    verts: Vec<MaskVertex>,
    vbuf: Buffer,
    ar_buf: Buffer,
    warps: Vec<[f32; 8]>,
    flip: usize,
    hist_ok: bool,
    ring: usize,
    n_out: usize,
    /// Số khung đã nộp mà card chưa vẽ xong.
    pending: Arc<AtomicUsize>,
    clock: Option<Clock>,
}

const N_BLUR: usize = 14;
/// "Lấy nét theo người" mức 100 làm mờ nền bằng chừng này của "Xoá phông".
const FOCUS_BLUR: f32 = 0.6;
const VBUF_CAP: u64 = (std::mem::size_of::<MaskVertex>() * 700 * 6 * 6 / 5) as u64;
const AR_CAP: u64 = (std::mem::size_of::<ArVertex>() * 6 * 6 * 6) as u64;

impl Pipeline {
    /// `n_out`: số ảnh kết quả luân phiên (3 cho xem trực tiếp, 1 cho xử lý ảnh tĩnh).
    pub fn new(dev: &Device, queue: &Queue, n_out: usize) -> Self {
        Self::build(dev, queue, n_out, None)
    }

    /// Bản thứ hai dùng chung shader đã biên dịch (xử lý ảnh chụp song song với xem trực tiếp).
    pub fn sibling(&self, n_out: usize) -> Self {
        Self::build(&self.dev, &self.queue, n_out, Some(self.pipes.clone()))
    }

    fn compile(dev: &Device) -> Pipes {
        let code = format!("{}\n{}", crate::params::wgsl_consts(), include_str!("shader.wgsl"));
        let sm = dev.create_shader_module(ShaderModuleDescriptor { label: Some("pb"), source: ShaderSource::Wgsl(code.into()) });
        let vb = |n: u64, a: &'static [VertexAttribute]| VertexBufferLayout { array_stride: n, step_mode: VertexStepMode::Vertex, attributes: a };
        const FACE: [VertexAttribute; 4] = vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4];
        const AR: [VertexAttribute; 3] = vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32];
        let pipe = |vs: &str, fs: &str, bufs: &[Option<VertexBufferLayout>], fmts: &[TextureFormat], blend: Option<BlendState>| {
            let targets: Vec<_> = fmts.iter().map(|f| Some(ColorTargetState { format: *f, blend, write_mask: ColorWrites::ALL })).collect();
            dev.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(fs),
                layout: None,
                vertex: VertexState { module: &sm, entry_point: Some(vs), compilation_options: Default::default(), buffers: bufs },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(FragmentState { module: &sm, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        let full = |fs: &str, fmts: &[TextureFormat]| pipe("vs_full", fs, &[], fmts, None);
        let max = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Max };
        Pipes {
            convert: full("fs_convert", &[F16]),
            half: full("fs_half", &[F16]),
            mom_h: full("fs_mom_h", &[F32, F32]),
            mom_v: full("fs_mom_v", &[F16, F16]),
            blur2_f16: full("fs_blur2", &[F16, F16]),
            blur2_u8: full("fs_blur2", &[U8, U8]),
            blur: full("fs_blur", &[F16]),
            mask: full("fs_mask", &[U8]),
            face: pipe("vs_face", "fs_face", &[Some(vb(std::mem::size_of::<MaskVertex>() as u64, &FACE))], &[U8, U8], Some(BlendState { color: max, alpha: max })),
            low: full("fs_low", &[F16]),
            bg_pre: full("fs_bg_pre", &[F16]),
            bokeh: full("fs_bokeh", &[F16]),
            bokeh2: full("fs_bokeh2", &[F16]),
            glow: full("fs_glow", &[F16]),
            grade: full("fs_grade", &[F16]),
            fin: full("fs_final", &[U8]),
            ar: pipe("vs_ar", "fs_ar", &[Some(vb(std::mem::size_of::<ArVertex>() as u64, &AR))], &[U8], Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
        }
    }

    fn build(dev: &Device, queue: &Queue, n_out: usize, pipes: Option<Pipes>) -> Self {
        let pipes = pipes.unwrap_or_else(|| Self::compile(dev));
        let buf = |label, size, usage| dev.create_buffer(&BufferDescriptor { label: Some(label), size, usage: usage | BufferUsages::COPY_DST, mapped_at_creation: false });
        let lut = dev.create_texture(&TextureDescriptor {
            label: Some("lut"),
            size: Extent3d { width: LUT_N as u32, height: LUT_N as u32, depth_or_array_layers: LUT_N as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: F16,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Self {
            smp: dev.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..Default::default() }),
            ubo: buf("u", std::mem::size_of::<Uniforms>() as u64, BufferUsages::UNIFORM),
            blurs: (0..N_BLUR).map(|_| buf("b", 16, BufferUsages::UNIFORM)).collect(),
            vbuf: buf("face", VBUF_CAP, BufferUsages::VERTEX),
            ar_buf: buf("ar", AR_CAP, BufferUsages::VERTEX),
            seg: make(dev, "seg", 256, 256, U8, TextureUsages::COPY_DST),
            matte: None,
            ar3d: None,
            lut_view: lut.create_view(&Default::default()),
            lut,
            lut_of: 0,
            pipes,
            dev: dev.clone(),
            queue: queue.clone(),
            tg: None,
            src: None,
            verts: Vec::new(),
            warps: Vec::new(),
            flip: 0,
            hist_ok: false,
            ring: 0,
            pending: Default::default(),
            clock: Clock::new(dev, queue),
            n_out,
        }
    }

    pub fn sprite(&self, w: u32, h: u32, premul_rgba: &[u8]) -> ArSprite {
        // Mip thủ công bằng cách nạp đúng cỡ hiển thị; ở đây chỉ cần một mức.
        let t = make(&self.dev, "ar", w, h, U8, TextureUsages::COPY_DST);
        self.upload(&t.tex, w, h, 4, premul_rgba);
        ArSprite { view: t.view }
    }

    fn upload(&self, t: &Texture, w: u32, h: u32, bpp: u32, data: &[u8]) {
        self.queue.write_texture(
            t.as_image_copy(),
            data,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) },
            Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    pub fn set_seg(&self, mask: &[u8]) {
        self.upload(&self.seg.tex, 256, 256, 4, mask);
    }

    pub fn set_matte(&mut self, m: Option<&Matte>) {
        let Some(m) = m else { return self.matte = None };
        if !self.matte.as_ref().is_some_and(|o| (o.0, o.1) == (m.w, m.h)) {
            self.matte = Some((m.w, m.h, make(&self.dev, "matte", m.w as u32, m.h as u32, TextureFormat::R8Unorm, TextureUsages::COPY_DST)));
        }
        self.upload(&self.matte.as_ref().unwrap().2.tex, m.w as u32, m.h as u32, 1, &m.a);
    }

    fn set_frame(&mut self, f: &Frame, [w, h]: [u32; 2]) {
        let same = self.src.as_ref().is_some_and(|s| s.w == f.width && s.h == f.height && s.format == f.format);
        if !same {
            let c = TextureUsages::COPY_DST;
            let (a, uv) = match f.format {
                PixelFormat::Nv12 => (
                    make(&self.dev, "y", f.width, f.height, TextureFormat::R8Unorm, c),
                    Some(make(&self.dev, "uv", f.width / 2, f.height / 2, TextureFormat::Rg8Unorm, c)),
                ),
                PixelFormat::Rgba => (make(&self.dev, "rgba", f.width, f.height, U8, c), None),
            };
            self.src = Some(Source { w: f.width, h: f.height, format: f.format, a, uv });
        }
        let s = self.src.as_ref().unwrap();
        let n = (f.width * f.height) as usize;
        match &s.uv {
            Some(uv) => {
                self.upload(&s.a.tex, f.width, f.height, 1, &f.data[..n]);
                self.upload(&uv.tex, f.width / 2, f.height / 2, 2, &f.data[n..]);
            }
            None => self.upload(&s.a.tex, f.width, f.height, 4, &f.data),
        }
        if !self.tg.as_ref().is_some_and(|t| t.w == w && t.h == h) {
            let mut t = Targets::new(&self.dev, w, h);
            for _ in 0..self.n_out {
                t.out.push(make(&self.dev, "out", w, h, U8, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC));
            }
            self.tg = Some(t);
            self.hist_ok = false;
        }
    }

    /// Render một khung; trả về texture kết quả RGBA8 (dùng luân phiên).
    pub fn render(&mut self, job: &Job) -> Texture {
        self.set_frame(job.frame, job.size);
        let of = std::ptr::from_ref(job.look) as usize;
        if self.lut_of != of {
            self.lut_of = of;
            let n = LUT_N as u32;
            self.queue.write_texture(
                self.lut.as_image_copy(),
                bytemuck::cast_slice(&job.look.bake()),
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 8), rows_per_image: Some(n) },
                Extent3d { width: n, height: n, depth_or_array_layers: n },
            );
        }
        let (w, h) = (job.size[0] as f32, job.size[1] as f32);
        let pr = job.params;
        // Bán kính lọc theo mặt lớn nhất; không có mặt thì theo cỡ khung.
        let face_w = job.faces.iter().map(|f| f.width).fold(0.0f32, f32::max);
        let fw = if face_w > 0.0 { face_w } else { h * 0.25 };
        geom::warps(job.faces, pr, &mut self.warps);
        geom::mask_mesh(job.faces, [w, h], &mut self.verts);
        self.verts.truncate(VBUF_CAP as usize / std::mem::size_of::<MaskVertex>());

        let mut u = Uniforms::zeroed();
        let eps = 0.0010 + 0.0050 * pr.get(P::SMOOTH);
        let temporal = job.temporal && self.hist_ok;
        u.size = [w, h, 1.0 / w, 1.0 / h];
        u.src = [job.mirror as u8 as f32, (job.frame.format == PixelFormat::Nv12) as u8 as f32, (job.frame.height >= 720) as u8 as f32, temporal as u8 as f32];
        let motion = &job.motion[..job.motion.len().min(6)];
        u.misc = [job.seed, self.warps.len() as f32, job.seg as u8 as f32, motion.len() as f32];
        let strength = if job.look.id == "none" { 0.0 } else { job.look_strength.clamp(0.0, 1.0) };
        let replaced = job.backdrop.is_some() || job.bg_index > 0;
        u.look = [strength, if job.backdrop.is_some() { 2.0 } else { replaced as u8 as f32 }, eps, fw];
        if let Some(b) = job.backdrop {
            // Cắt giữa sao cho ảnh nền phủ kín khung.
            let px = (b.w / w).min(b.h / h);
            u.back = [px * w / b.w, px * h / b.h, px.log2().max(0.0), px];
        }
        let srgb = |c: [u8; 3]| c.map(|v| v as f32 / 255.0);
        let lip = oklab(srgb(LIP_COLORS[job.lip_index.min(LIP_COLORS.len() - 1)]).map(to_linear));
        // Không có ai để lấy nét thì không làm mờ gì cả.
        let foc: Vec<_> = job.faces.iter().zip(job.focus.iter().copied().chain(std::iter::repeat(1.0))).take(6).collect();
        let focus = if job.seg { pr.get(P::FOCUS) * foc.iter().map(|f| f.1).fold(0.0, f32::max) } else { 0.0 };
        for (o, (f, k)) in u.foc.iter_mut().zip(&foc) {
            let c = f.center();
            *o = [c[0] / w, c[1] / h, f.width.max(1.0) / h, *k];
        }
        for (o, f) in u.sty.iter_mut().zip(job.faces) {
            *o = [f.masc.clamp(0.0, 1.0), job.makeup as u8 as f32, 0.0, 0.0];
        }
        u.wb = [job.wb[0], job.wb[1], job.wb[2], self.matte.is_some() as u8 as f32];
        u.lip = [lip[0], lip[1], lip[2], foc.len() as f32];
        let bg = srgb(BG_COLORS[job.bg_index.min(BG_COLORS.len() - 1)]);
        u.bg = [bg[0], bg[1], bg[2], focus];
        u.fx = job.look.fx.map(|v| v * strength);
        for (i, v) in pr.0.iter().enumerate() {
            u.p[i / 4][i % 4] = v / 100.0;
        }
        for (to, from) in [(&mut u.seg, motion), (&mut u.mat, &job.matte_motion[..job.matte_motion.len().min(6)])] {
            for (o, m) in to.chunks_exact_mut(2).zip(from) {
                o[0] = [m.now[0], m.now[1], m.then[0], m.then[1]];
                o[1] = [m.scale, m.radius, m.fade, 0.0]; // độ hiện 0 = ô trống, shader bỏ qua
            }
        }
        u.warp[..self.warps.len()].copy_from_slice(&self.warps);
        self.queue.write_buffer(&self.ubo, 0, bytemuck::bytes_of(&u));
        if !self.verts.is_empty() {
            self.queue.write_buffer(&self.vbuf, 0, bytemuck::cast_slice(&self.verts));
        }
        let ar_n = job.ar_vertices.len().min(AR_CAP as usize / std::mem::size_of::<ArVertex>());
        if ar_n > 0 {
            self.queue.write_buffer(&self.ar_buf, 0, bytemuck::cast_slice(&job.ar_vertices[..ar_n]));
        }

        self.flip ^= 1;
        self.ring = (self.ring + 1) % self.n_out;
        self.hist_ok = true;
        let t = self.tg.as_ref().unwrap();
        let (base, hist) = (&t.base[self.flip], &t.base[self.flip ^ 1]);
        let out = &t.out[self.ring];
        let src = self.src.as_ref().unwrap();
        let ps = &self.pipes;
        let mut enc = self.dev.create_command_encoder(&Default::default());
        let timed = self.clock.as_mut().is_some_and(|c| c.start(&mut enc));
        let mut nb = 0;
        let mut blur = |dir: [f32; 2], sigma: f32, sigma_b: f32| {
            let b = &self.blurs[nb];
            nb += 1;
            self.queue.write_buffer(b, 0, bytemuck::bytes_of(&Blur { dir, sigma, sigma_b }));
            b
        };
        let mut pass = |p: &RenderPipeline, to: &[&Tex], from: &[(u32, &TextureView)], b: Option<&Buffer>, uni: bool, samp: bool| {
            let mut e: Vec<BindGroupEntry> = from.iter().map(|(i, v)| BindGroupEntry { binding: *i, resource: BindingResource::TextureView(v) }).collect();
            if uni {
                e.push(BindGroupEntry { binding: 0, resource: self.ubo.as_entire_binding() });
            }
            if samp {
                e.push(BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.smp) });
            }
            if let Some(b) = b {
                e.push(BindGroupEntry { binding: 23, resource: b.as_entire_binding() });
            }
            let bg = self.dev.create_bind_group(&BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(0), entries: &e });
            let att: Vec<_> = to.iter().map(|t| Some(color(&t.view))).collect();
            let mut rp = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &att, ..Default::default() });
            rp.set_pipeline(p);
            rp.set_bind_group(0, &bg, &[]);
            rp.draw(0..3, 0..1);
        };

        // 1. Nạp khung. Texture không dùng vẫn phải gắn: mượn texture bất kỳ cùng loại.
        let (y, uv, rgba) = match &src.uv {
            Some(uv) => (&src.a.view, &uv.view, &self.seg.view),
            None => (&self.seg.view, &self.seg.view, &src.a.view),
        };
        pass(&ps.convert, &[base], &[(2, y), (3, uv), (4, rgba), (5, &hist.view)], None, true, true);
        pass(&ps.half, &[&t.half], &[(6, &base.view)], None, false, true);

        // 2. Lọc dẫn hướng ở nửa độ phân giải.
        let s = (fw * 0.5 * 0.026).clamp(1.6, 9.0);
        let hx = [2.0 / w, 0.0];
        let hy = [0.0, 2.0 / h];
        pass(&ps.mom_h, &[&t.mom[0], &t.mom[1]], &[(7, &t.half.view)], Some(blur(hx, s, s)), false, false);
        pass(&ps.mom_v, &[&t.ab[0], &t.ab[1]], &[(8, &t.mom[0].view), (9, &t.mom[1].view)], Some(blur(hy, s, s)), true, false);
        let s2 = s * 0.8;
        pass(&ps.blur2_f16, &[&t.ab[2], &t.ab[3]], &[(21, &t.ab[0].view), (22, &t.ab[1].view)], Some(blur(hx, s2, s2)), false, true);
        pass(&ps.blur2_f16, &[&t.ab[0], &t.ab[1]], &[(21, &t.ab[2].view), (22, &t.ab[3].view)], Some(blur(hy, s2, s2)), false, true);

        // 3. Mặt nạ tách lớp + mặt nạ khuôn mặt.
        let matte = self.matte.as_ref().map_or(&self.seg.view, |m| &m.2.view);
        pass(&ps.mask, &[&t.mask], &[(7, &t.half.view), (15, &self.seg.view), (24, matte)], None, true, true);
        {
            let att = [Some(color(&t.m[0].view)), Some(color(&t.m[1].view))];
            let mut rp = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &att, ..Default::default() });
            if !self.verts.is_empty() {
                rp.set_pipeline(&ps.face);
                rp.set_vertex_buffer(0, self.vbuf.slice(..));
                rp.draw(0..self.verts.len() as u32, 0..1);
            }
        }
        let mut pass = |p: &RenderPipeline, to: &[&Tex], from: &[(u32, &TextureView)], b: Option<&Buffer>, uni: bool| {
            let mut e: Vec<BindGroupEntry> = from.iter().map(|(i, v)| BindGroupEntry { binding: *i, resource: BindingResource::TextureView(v) }).collect();
            e.push(BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.smp) });
            if uni {
                e.push(BindGroupEntry { binding: 0, resource: self.ubo.as_entire_binding() });
            }
            if let Some(b) = b {
                e.push(BindGroupEntry { binding: 23, resource: b.as_entire_binding() });
            }
            let bg = self.dev.create_bind_group(&BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(0), entries: &e });
            let att: Vec<_> = to.iter().map(|t| Some(color(&t.view))).collect();
            let mut rp = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &att, ..Default::default() });
            rp.set_pipeline(p);
            rp.set_bind_group(0, &bg, &[]);
            rp.draw(0..3, 0..1);
        };
        // Mép môi/mắt mềm vừa đủ; đốm má/quầng mắt vốn đã mềm.
        let sm = (fw * 0.5 * 0.0085).clamp(0.7, 5.0);
        let sm2 = (fw * 0.5 * 0.02).clamp(1.0, 10.0);
        pass(&ps.blur2_u8, &[&t.m[2], &t.m[3]], &[(21, &t.m[0].view), (22, &t.m[1].view)], Some(blur(hx, sm, sm2)), false);
        pass(&ps.blur2_u8, &[&t.m[0], &t.m[1]], &[(21, &t.m[2].view), (22, &t.m[3].view)], Some(blur(hy, sm, sm2)), false);

        // 4. Sắc da cục bộ.
        pass(&ps.low, &[&t.low[0]], &[(7, &t.half.view), (12, &t.mask.view), (13, &t.m[0].view), (14, &t.m[1].view)], None, true);
        let sl = (fw / 8.0 * 0.16).clamp(1.5, 16.0);
        pass(&ps.blur, &[&t.low[1]], &[(21, &t.low[0].view)], Some(blur([8.0 / w, 0.0], sl, sl)), false);
        pass(&ps.blur, &[&t.low[0]], &[(21, &t.low[1].view)], Some(blur([0.0, 8.0 / h], sl, sl)), false);

        // 5. Xoá phông (chỉ khi dùng).
        // Thay nền cũng cần ước lượng màu nền cũ quanh mép tóc để gỡ viền.
        let blur_amount = if replaced { 0.42 } else { pr.get(P::BGBLUR).max(focus * FOCUS_BLUR) };
        if blur_amount > 0.0 && job.seg {
            let r = blur_amount.powf(1.3) * 0.036 * h + 1.0;
            pass(&ps.bg_pre, &[&t.bg[0]], &[(7, &t.half.view), (12, &t.mask.view)], None, true);
            pass(&ps.bokeh, &[&t.bg[1]], &[(21, &t.bg[0].view)], Some(blur([0.0; 2], r, 0.0)), true);
            pass(&ps.bokeh2, &[&t.bg[0]], &[(21, &t.bg[1].view)], Some(blur([0.0; 2], (r * 0.24).max(1.5), 0.0)), true);
        }

        // 6. Ánh sáng khuếch tán.
        let sg = (h / 1080.0 * 7.0).clamp(3.0, 14.0);
        pass(&ps.glow, &[&t.glow[0]], &[(7, &t.half.view)], None, false);
        pass(&ps.blur, &[&t.glow[1]], &[(21, &t.glow[0].view)], Some(blur([4.0 / w, 0.0], sg, sg)), false);
        pass(&ps.blur, &[&t.glow[0]], &[(21, &t.glow[1].view)], Some(blur([0.0, 4.0 / h], sg, sg)), false);

        // 7-8. Ghép tất cả.
        let views = [
            (6, &base.view), (7, &t.half.view), (10, &t.ab[0].view), (11, &t.ab[1].view), (12, &t.mask.view), (13, &t.m[0].view),
            (14, &t.m[1].view), (16, &t.bg[0].view), (17, &t.low[0].view), (18, &t.glow[0].view), (19, &self.lut_view),
            (25, job.backdrop.map_or(&self.seg.view, |b| &b.view)),
        ];
        pass(&ps.grade, &[&t.graded], &views, None, true);
        pass(&ps.fin, &[out], &[(20, &t.graded.view)], None, true);

        // 9. Phụ kiện AR.
        if ar_n > 0 {
            let att = [Some(RenderPassColorAttachment { ops: Operations { load: LoadOp::Load, store: StoreOp::Store }, ..color(&out.view) })];
            let mut rp = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &att, ..Default::default() });
            rp.set_pipeline(&ps.ar);
            rp.set_vertex_buffer(0, self.ar_buf.slice(..));
            for (r, i) in job.ar {
                let Some(s) = job.sprites.get(*i) else { continue };
                if r.end as usize > ar_n {
                    break;
                }
                let bg = self.dev.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &ps.ar.get_bind_group_layout(0),
                    entries: &[
                        BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.smp) },
                        BindGroupEntry { binding: 21, resource: BindingResource::TextureView(&s.view) },
                    ],
                });
                rp.set_bind_group(0, &bg, &[]);
                rp.draw(r.clone(), 0..1);
            }
        }
        // 10. Phụ kiện AR 3D: vẽ đè lên ảnh, dùng bản sao ảnh làm môi trường phản xạ.
        if let Some(j) = job.ar3d.as_ref().filter(|j| !j.heads.is_empty()) {
            let copy = t.scene.get_or_init(|| make(&self.dev, "scene", t.w, t.h, U8, TextureUsages::COPY_DST));
            enc.copy_texture_to_texture(out.tex.as_image_copy(), copy.tex.as_image_copy(), out.tex.size());
            let input = ar3d::Input { size: [t.w, t.h], heads: j.heads, item: j.item, scene: &copy.view, mask: &t.mask.view, time: j.time, model: j.model };
            self.ar3d.get_or_insert_with(|| Ar3d::new(&self.dev, &self.queue)).render(&self.dev, &self.queue, &mut enc, &input, &out.view);
        }
        if let Some(c) = self.clock.as_mut().filter(|_| timed) {
            c.stop(&mut enc);
        }
        self.queue.submit([enc.finish()]);
        if let Some(c) = self.clock.as_mut().filter(|_| timed) {
            c.sent([t.w, t.h]);
        }
        self.pending.fetch_add(1, Relaxed);
        let pending = self.pending.clone();
        self.queue.on_submitted_work_done(move || {
            pending.fetch_sub(1, Relaxed);
        });
        out.tex.clone()
    }

    /// Số khung card còn nợ. Không chờ: chỉ hỏi, để luồng giao diện vẫn nộp lệnh được.
    pub fn pending(&self) -> usize {
        let _ = self.dev.poll(PollType::Poll);
        self.pending.load(Relaxed)
    }

    /// Card mất bao nhiêu mili giây cho một khung đã vẽ xong gần đây, và cỡ của khung đó. Mỗi lần đo chỉ trả về một lần.
    pub fn draw_ms(&mut self) -> Option<(f32, [u32; 2])> {
        self.clock.as_mut()?.read()
    }

    pub fn warp_ops(&self) -> &[[f32; 8]] {
        &self.warps
    }

    pub fn reset_history(&mut self) {
        self.hist_ok = false;
    }

    /// Giải phóng texture khi không dùng (sau khi xử lý ảnh chụp).
    pub fn release(&mut self) {
        self.tg = None;
        self.src = None;
        self.matte = None;
        self.ar3d = None;
        self.hist_ok = false;
    }

    /// Đọc kết quả về RAM (RGBA8 khít dòng).
    pub fn read_back(&self, t: &Texture) -> anyhow::Result<image::RgbaImage> {
        let (w, h) = (t.width(), t.height());
        let row = (w * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.dev.create_buffer(&BufferDescriptor { label: Some("read"), size: (row * h) as u64, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = self.dev.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.as_image_copy(),
            TexelCopyBufferInfo { buffer: &buf, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            t.size(),
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.dev.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        let data = buf.slice(..).get_mapped_range()?;
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for r in data.chunks_exact(row as usize) {
            px.extend_from_slice(&r[..(w * 4) as usize]);
        }
        drop(data);
        Ok(image::RgbaImage::from_raw(w, h, px).unwrap())
    }
}

/// Đồng hồ trên card đồ hoạ. Mỗi lúc chỉ đo một khung, đọc kết quả khi có nên không bao giờ phải chờ.
struct Clock {
    set: QuerySet,
    ticks: Buffer,
    read: Buffer,
    /// Mili giây mỗi nhịp.
    unit: f32,
    /// 0 rảnh, 1 đang đợi card, 2 đọc được, 3 lỗi.
    state: Arc<AtomicUsize>,
    size: [u32; 2],
}
impl Clock {
    const NEEDS: Features = Features::TIMESTAMP_QUERY.union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
    fn new(dev: &Device, queue: &Queue) -> Option<Self> {
        if !dev.features().contains(Self::NEEDS) {
            return None;
        }
        let buf = |usage| dev.create_buffer(&BufferDescriptor { label: Some("clock"), size: 16, usage, mapped_at_creation: false });
        Some(Self {
            set: dev.create_query_set(&QuerySetDescriptor { label: Some("clock"), ty: QueryType::Timestamp, count: 2 }),
            ticks: buf(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            read: buf(BufferUsages::MAP_READ | BufferUsages::COPY_DST),
            unit: queue.get_timestamp_period() * 1e-6,
            state: Default::default(),
            size: [0; 2],
        })
    }
    fn start(&mut self, enc: &mut CommandEncoder) -> bool {
        let free = self.state.load(Relaxed) == 0;
        if free {
            enc.write_timestamp(&self.set, 0);
        }
        free
    }
    fn stop(&self, enc: &mut CommandEncoder) {
        enc.write_timestamp(&self.set, 1);
        enc.resolve_query_set(&self.set, 0..2, &self.ticks, 0);
        enc.copy_buffer_to_buffer(&self.ticks, 0, &self.read, 0, 16);
    }
    fn sent(&mut self, size: [u32; 2]) {
        self.size = size;
        self.state.store(1, Relaxed);
        let state = self.state.clone();
        self.read.slice(..).map_async(MapMode::Read, move |r| state.store(if r.is_ok() { 2 } else { 3 }, std::sync::atomic::Ordering::Release));
    }
    fn read(&mut self) -> Option<(f32, [u32; 2])> {
        if self.state.load(std::sync::atomic::Ordering::Acquire) != 2 {
            return None;
        }
        let ticks: [u64; 2] = {
            let d = self.read.slice(..).get_mapped_range().ok()?;
            [0, 8].map(|i| u64::from_le_bytes(std::array::from_fn(|k| d[i + k])))
        };
        self.read.unmap();
        self.state.store(0, Relaxed);
        // Card đổi xung có thể làm đồng hồ chạy lùi: bỏ lần đo đó.
        (ticks[1] > ticks[0]).then(|| ((ticks[1] - ticks[0]) as f32 * self.unit, self.size))
    }
}

fn color(v: &TextureView) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment { view: v, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store } }
}
