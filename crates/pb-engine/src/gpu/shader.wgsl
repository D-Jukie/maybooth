// Pipeline làm đẹp + màu. Các hằng P_* được sinh từ params.rs và nối vào đầu file.
struct U {
    size: vec4<f32>,      // w, h, 1/w, 1/h
    src: vec4<f32>,       // mirror, nv12?, bt709?, có khung trước?
    misc: vec4<f32>,      // seed hạt phim, số phép warp, có mặt nạ tách lớp?, số mặt
    look: vec4<f32>,      // cường độ LUT, thay nền? (1 màu, 2 ảnh), eps lọc da, bề rộng mặt (px đầy đủ)
    lip: vec4<f32>,       // màu son OKLab, số mặt để lấy nét
    bg: vec4<f32>,        // màu nền sRGB, độ mạnh lấy nét theo người
    fx: vec4<f32>,        // hạt, quầng đỏ, tối góc, hào quang của bộ lọc
    foc: array<vec4<f32>, 6>,    // mỗi mặt: tâm uv, bề rộng / cao khung, độ nét 0..1
    sty: array<vec4<f32>, 6>,    // mỗi mặt: kiểu làm đẹp (0 nữ .. 1 nam), lượng son phấn 0..1
    wb: vec4<f32>,               // hệ số cân bằng trắng tự động, có lớp tách nền chất lượng cao?
    back: vec4<f32>,             // ảnh nền: tỉ lệ cắt x, y; mức mip vừa cỡ khung; cỡ điểm ảnh (px ảnh nền / px khung)
    p: array<vec4<f32>, 12>,
    seg: array<vec4<f32>, 12>,   // mỗi mặt 2 ô: (tâm nay uv, tâm lúc tách uv), (tỉ lệ, bán kính ảnh hưởng, độ hiện, 0)
    mat: array<vec4<f32>, 12>,   // như seg, cho lớp tách nền chất lượng cao
    warp: array<vec4<f32>, 224>, // mỗi phép 2 ô: (tâm px, bán kính, loại), (vector px hoặc hệ số)
};
struct B { dir: vec2<f32>, sigma: f32, sigma_b: f32 };

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var t_y: texture_2d<f32>;
@group(0) @binding(3) var t_uv: texture_2d<f32>;
@group(0) @binding(4) var t_rgba: texture_2d<f32>;
@group(0) @binding(5) var t_hist: texture_2d<f32>;
@group(0) @binding(6) var t_base: texture_2d<f32>;
@group(0) @binding(7) var t_half: texture_2d<f32>;
@group(0) @binding(8) var t_mom_a: texture_2d<f32>;
@group(0) @binding(9) var t_mom_b: texture_2d<f32>;
@group(0) @binding(10) var t_ab_a: texture_2d<f32>;
@group(0) @binding(11) var t_ab_b: texture_2d<f32>;
@group(0) @binding(12) var t_mask: texture_2d<f32>;
@group(0) @binding(13) var t_m1: texture_2d<f32>;
@group(0) @binding(14) var t_m2: texture_2d<f32>;
@group(0) @binding(15) var t_seg: texture_2d<f32>;
@group(0) @binding(16) var t_bg: texture_2d<f32>;
@group(0) @binding(17) var t_low: texture_2d<f32>;
@group(0) @binding(18) var t_glow: texture_2d<f32>;
@group(0) @binding(19) var t_lut: texture_3d<f32>;
@group(0) @binding(20) var t_graded: texture_2d<f32>;
@group(0) @binding(21) var t_a: texture_2d<f32>;
@group(0) @binding(22) var t_b: texture_2d<f32>;
@group(0) @binding(23) var<uniform> b: B;
@group(0) @binding(24) var t_matte: texture_2d<f32>;
@group(0) @binding(25) var t_back: texture_2d<f32>;

fn P(i: u32) -> f32 { return u.p[i / 4u][i % 4u]; }
fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3(0.299, 0.587, 0.114)); }
fn tex(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> { return textureSampleLevel(t, smp, uv, 0.0); }

fn to_lin(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, v <= vec3(0.04045));
}
fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(1.055 * pow(v, vec3(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3(0.0031308));
}
fn oklab(c: vec3<f32>) -> vec3<f32> {
    let m = vec3(dot(c, vec3(0.41222147, 0.53633254, 0.05144599)), dot(c, vec3(0.2119035, 0.68069955, 0.10739696)), dot(c, vec3(0.08830246, 0.28171884, 0.6299787)));
    let l = pow(max(m, vec3(0.0)), vec3(1.0 / 3.0));
    return vec3(dot(l, vec3(0.21045426, 0.79361779, -0.00407205)), dot(l, vec3(1.9779985, -2.4285922, 0.45059371)), dot(l, vec3(0.02590404, 0.78277177, -0.80867577)));
}
fn oklab_inv(c: vec3<f32>) -> vec3<f32> {
    let l = vec3(c.x + 0.39633778 * c.y + 0.21580376 * c.z, c.x - 0.10556135 * c.y - 0.06385417 * c.z, c.x - 0.08948418 * c.y - 1.29148554 * c.z);
    let m = l * l * l;
    return vec3(dot(m, vec3(4.07674166, -3.30771159, 0.23096993)), dot(m, vec3(-1.268438, 2.6097574, -0.3413194)), dot(m, vec3(-0.00419609, -0.70347614, 1.7076147)));
}
fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

struct V { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_full(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

// ------------------------------------------------------------------ 1. nạp khung
fn src_rgb(uv: vec2<f32>) -> vec3<f32> {
    if (u.src.y > 0.5) {
        let y = (tex(t_y, uv).r * 255.0 - 16.0) / 219.0;
        let c = (tex(t_uv, uv).rg * 255.0 - 128.0) / 224.0;
        if (u.src.z > 0.5) {
            return clamp(vec3(y + 1.5748 * c.y, y - 0.1873 * c.x - 0.4681 * c.y, y + 1.8556 * c.x), vec3(0.0), vec3(1.0));
        }
        return clamp(vec3(y + 1.402 * c.y, y - 0.3441 * c.x - 0.7141 * c.y, y + 1.772 * c.x), vec3(0.0), vec3(1.0));
    }
    return tex(t_rgba, uv).rgb;
}
@fragment fn fs_convert(v: V) -> @location(0) vec4<f32> {
    let uv = vec2(mix(v.uv.x, 1.0 - v.uv.x, u.src.x), v.uv.y);
    var c = src_rgb(uv);
    let dn = P(P_DENOISE);
    var mean = c;
    if (dn > 0.0) {
        // Không gian: bilateral 8 điểm, chỉ san nhiễu biên độ nhỏ.
        var acc = c; var ws = 1.0;
        for (var i = 0; i < 8; i++) {
            let a = f32(i) * 0.7853982;
            let r = select(1.0, 2.0, (i & 1) == 1);
            let s = src_rgb(uv + vec2(cos(a), sin(a)) * r * u.size.zw);
            let d = s - c;
            let w = exp(-dot(d, d) / (0.0004 + 0.0022 * dn));
            acc += s * w; ws += w; mean += s;
        }
        c = mix(c, acc / ws, min(dn * 1.2, 1.0));
        mean /= 9.0;
    }
    // Cân bằng trắng ngay từ đầu để mọi bước sau (da, nền, hào quang) làm việc trên màu đúng.
    c = to_srgb(to_lin(c) * u.wb.rgb);
    if (dn > 0.0) {
        // Thời gian: trộn với khung trước ở vùng đứng yên (so trên trung bình để không nhầm nhiễu là chuyển động).
        if (u.src.w > 0.5) {
            let h = tex(t_hist, v.uv).rgb;
            let e = abs(to_srgb(to_lin(mean) * u.wb.rgb) - h);
            let m = max(e.r, max(e.g, e.b));
            c = mix(c, h, dn * 0.86 * (1.0 - smoothstep(0.012, 0.05, m)));
        }
    }
    return vec4(c, 1.0);
}
@fragment fn fs_half(v: V) -> @location(0) vec4<f32> { return vec4(tex(t_base, v.uv).rgb, 1.0); }

// ------------------------------------------------------------------ 2. lọc dẫn hướng (tách nền da / chi tiết)
struct Two { @location(0) a: vec4<f32>, @location(1) b: vec4<f32> };
@fragment fn fs_mom_h(v: V) -> Two {
    let c = vec2<i32>(v.pos.xy); let hi = vec2<i32>(textureDimensions(t_half)) - 1;
    let r = i32(min(ceil(b.sigma * 2.2), 20.0)); let k = -0.5 / (b.sigma * b.sigma);
    var a = vec4(0.0); var d = vec3(0.0); var ws = 0.0;
    for (var i = -r; i <= r; i++) {
        let p = textureLoad(t_half, clamp(c + vec2(i, 0), vec2(0), hi), 0).rgb;
        let l = luma(p); let w = exp(k * f32(i * i));
        a += w * vec4(p, l * l); d += w * p * l; ws += w;
    }
    return Two(a / ws, vec4(d / ws, 1.0));
}
@fragment fn fs_mom_v(v: V) -> Two {
    let c = vec2<i32>(v.pos.xy); let hi = vec2<i32>(textureDimensions(t_mom_a)) - 1;
    let r = i32(min(ceil(b.sigma * 2.2), 20.0)); let k = -0.5 / (b.sigma * b.sigma);
    var a = vec4(0.0); var d = vec3(0.0); var ws = 0.0;
    for (var i = -r; i <= r; i++) {
        let q = clamp(c + vec2(0, i), vec2(0), hi); let w = exp(k * f32(i * i));
        a += w * textureLoad(t_mom_a, q, 0); d += w * textureLoad(t_mom_b, q, 0).rgb; ws += w;
    }
    a /= ws; d /= ws;
    let l = luma(a.rgb);
    let g = (d - l * a.rgb) / (max(a.a - l * l, 0.0) + u.look.z);
    return Two(vec4(g, 1.0), vec4(a.rgb - g * l, 1.0));
}

// ------------------------------------------------------------------ làm mờ Gauss tách trục (2 tap/lần nhờ nội suy)
fn gauss(t: texture_2d<f32>, uv: vec2<f32>, sigma: f32) -> vec4<f32> {
    var acc = tex(t, uv); var ws = 1.0;
    let k = -0.5 / (sigma * sigma); let r = i32(min(ceil(sigma * 2.4), 40.0));
    for (var i = 1; i <= r; i += 2) {
        let w1 = exp(k * f32(i * i)); let w2 = exp(k * f32((i + 1) * (i + 1)));
        let w = w1 + w2; let o = b.dir * (f32(i) + w2 / w);
        acc += (tex(t, uv + o) + tex(t, uv - o)) * w; ws += 2.0 * w;
    }
    return acc / ws;
}
@fragment fn fs_blur(v: V) -> @location(0) vec4<f32> { return gauss(t_a, v.uv, b.sigma); }
@fragment fn fs_blur2(v: V) -> Two { return Two(gauss(t_a, v.uv, b.sigma), gauss(t_b, v.uv, b.sigma_b)); }

// ------------------------------------------------------------------ 3. mặt nạ: phóng tách lớp 256² bám theo biên ảnh thật
/// Bù chuyển động: mặt nạ được tính ở khung cũ hơn 1-3 khung, dời theo khuôn mặt gần nhất.
fn follow(uv: vec2<f32>, fine: bool) -> vec2<f32> {
    var off = vec2(0.0); var ws = 0.02;
    let asp = vec2(u.size.x * u.size.w, 1.0);
    for (var i = 0u; i < 6u; i++) {
        var f = u.seg[i * 2u]; var g = u.seg[i * 2u + 1u];
        if (fine) { f = u.mat[i * 2u]; g = u.mat[i * 2u + 1u]; }
        if (g.z <= 0.0) { break; }
        let d = (uv - f.xy) * asp; let r = g.y;
        // Thân người nằm dưới mặt: ảnh hưởng kéo dài xuống.
        let e = vec2(d.x, select(d.y, d.y * 0.35, d.y > 0.0)) / r;
        let w = exp(-0.5 * dot(e, e)) * g.z;
        off += w * (f.zw + (uv - f.xy) * g.x - uv); ws += w;
    }
    return uv + off / ws;
}
@fragment fn fs_mask(v: V) -> @location(0) vec4<f32> {
    if (u.misc.z < 0.5) { return vec4(0.0, 0.0, 1.0, 0.0); }
    let suv = follow(v.uv, false);
    let c0 = tex(t_half, v.uv).rgb;
    let st = 1.0 / 256.0;
    var acc = vec4(0.0); var w = 0.0;
    for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
        let o = vec2(f32(x), f32(y)) * st;
        let d = tex(t_half, v.uv + o).rgb - c0;
        let k = exp(-f32(x * x + y * y) * 0.22 - dot(d, d) * 90.0);
        let q = suv + o;
        acc += k * tex(t_seg, vec2(mix(q.x, 1.0 - q.x, u.src.x), q.y)); w += k;
    } }
    let m = acc / w;
    var person = smoothstep(0.2, 0.8, m.b);
    if (u.wb.w > 0.5) {
        // Lớp tách nền riêng: mịn tới lọn tóc, chỉ bám lại theo biên ảnh chứ không gọt cứng mép.
        let mt = 1.0 / vec2<f32>(textureDimensions(t_matte)); let auv = follow(v.uv, true);
        var a = 0.0; var aw = 0.0;
        for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
            let o = vec2(f32(x), f32(y)) * mt;
            let d = tex(t_half, v.uv + o).rgb - c0;
            let k = exp(-f32(x * x + y * y) * 0.35 - dot(d, d) * 160.0);
            let q = auv + o;
            a += k * tex(t_matte, vec2(mix(q.x, 1.0 - q.x, u.src.x), q.y)).r; aw += k;
        } }
        person = clamp((a / aw - 0.05) / 0.9, 0.0, 1.0);
    }
    return vec4(smoothstep(0.12, 0.88, m.r), smoothstep(0.15, 0.85, m.g), person, m.a);
}

struct FV { @builtin(position) pos: vec4<f32>, @location(0) loc: vec2<f32>, @location(1) a: vec4<f32>, @location(2) b: vec4<f32> };
@vertex fn vs_face(@location(0) p: vec2<f32>, @location(1) loc: vec2<f32>, @location(2) a: vec4<f32>, @location(3) c: vec4<f32>) -> FV {
    return FV(vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), loc, a, c);
}
@fragment fn fs_face(v: FV) -> Two {
    let f = 1.0 - smoothstep(0.0, 1.0, length(v.loc));
    return Two(v.a * f, v.b * f);
}

/// Da thực sự: tách lớp ∩ không phải mắt/môi/mày/răng/tóc.
fn skin_at(uv: vec2<f32>, m: vec4<f32>, m1: vec4<f32>, m2: vec4<f32>) -> f32 {
    let feat = clamp(m1.r + m1.g * 1.3 + m1.b * 0.75 + m1.a, 0.0, 1.0);
    let s = select(m2.r, m.r, u.misc.z > 0.5);
    return s * (1.0 - feat) * (1.0 - 0.8 * m.g * u.misc.z);
}

// ------------------------------------------------------------------ 4. sắc da trung bình cục bộ (1/8)
@fragment fn fs_low(v: V) -> @location(0) vec4<f32> {
    var acc = vec4(0.0); let px = 1.0 / vec2<f32>(textureDimensions(t_half));
    for (var i = 0; i < 4; i++) {
        let q = v.uv + (vec2(f32(i & 1), f32(i >> 1u)) * 2.0 - 1.0) * px;
        let s = skin_at(q, tex(t_mask, q), tex(t_m1, q), tex(t_m2, q));
        acc += vec4(tex(t_half, q).rgb, 1.0) * s;
    }
    return acc * 0.25;
}

// ------------------------------------------------------------------ 5. lấy nét theo người + xoá phông quang học
/// Điểm này thuộc về người đang được lấy nét (1) hay người đứng xa phía sau (0)?
/// Mỗi điểm theo khuôn mặt gần nhất, tính bằng đơn vị bề rộng của chính mặt đó; thân kéo dài xuống dưới.
/// Trả về (độ nét, kiểu nam, lượng son phấn) của người tại điểm này.
fn people(uv: vec2<f32>) -> vec3<f32> {
    var num = vec3(0.0); var den = 0.0;
    for (var i = 0u; i < u32(u.lip.w); i++) {
        let f = u.foc[i];
        let d = (uv - f.xy) * vec2(u.size.x * u.size.w, 1.0) / f.z;
        let e = vec2(d.x, select(d.y, d.y * 0.35, d.y > 0.0));
        let q = dot(e, e) + 0.05; let w = 1.0 / (q * q * q);
        num += w * vec3(f.w, u.sty[i].xy); den += w;
    }
    let r = select(vec3(1.0, 0.0, 1.0), num / den, den > 0.0);
    return vec3(select(1.0, r.x, u.bg.w > 0.0), r.yz);
}
fn in_focus(uv: vec2<f32>) -> f32 { return people(uv).x; }
/// Vùng khuôn mặt đang được lấy nét, để tăng nét mắt/mi/tóc.
fn focus_face(uv: vec2<f32>) -> f32 {
    var m = 0.0;
    for (var i = 0u; i < u32(u.lip.w); i++) {
        let f = u.foc[i];
        let d = (uv - f.xy) * vec2(u.size.x * u.size.w, 1.0) / f.z;
        m = max(m, f.w * (1.0 - smoothstep(0.55, 1.15, length(d))));
    }
    return m;
}
@fragment fn fs_bg_pre(v: V) -> @location(0) vec4<f32> {
    let c = tex(t_half, v.uv).rgb;
    let w = 1.0 - smoothstep(0.05, 0.6, tex(t_mask, v.uv).b * in_focus(v.uv));
    // Đốm sáng nặng hơn => bokeh tròn, rực như ống kính thật.
    let k = w * (1.0 + 5.0 * smoothstep(0.72, 1.0, luma(c)));
    return vec4(c * c * k, k);
}
fn disc(t: texture_2d<f32>, uv: vec2<f32>, r: f32, n: i32, rot: f32) -> vec4<f32> {
    var acc = tex(t, uv);
    for (var i = 1; i <= n; i++) {
        let a = f32(i) * 2.3999632 + rot; let d = sqrt(f32(i) / f32(n)) * r;
        acc += tex(t, uv + vec2(cos(a), sin(a)) * d * u.size.zw);
    }
    return acc / f32(n + 1);
}
@fragment fn fs_bokeh(v: V) -> @location(0) vec4<f32> { return disc(t_a, v.uv, b.sigma, 72, 0.0); }
@fragment fn fs_bokeh2(v: V) -> @location(0) vec4<f32> { return disc(t_a, v.uv, b.sigma, 16, 1.0); }

// ------------------------------------------------------------------ 6. ánh sáng khuếch tán (1/4)
@fragment fn fs_glow(v: V) -> @location(0) vec4<f32> {
    let c = tex(t_half, v.uv).rgb;
    return vec4(c, smoothstep(0.72, 1.0, luma(c)));
}

// ------------------------------------------------------------------ 7. làm đẹp + màu
// Ảnh nền người dùng chọn, cắt giữa cho kín khung; "Xoá phông" làm mờ nó bằng đĩa mờ trên mức mip hợp cỡ.
fn backdrop(uv: vec2<f32>) -> vec3<f32> {
    let q = (uv - 0.5) * u.back.xy + 0.5;
    let blur = P(P_BGBLUR);
    if (blur <= 0.0) { return textureSampleLevel(t_back, smp, q, u.back.z).rgb; }
    let r = pow(blur, 1.3) * 0.036 * u.size.y + 0.5; // cùng bán kính với nền thật
    let lod = max(u.back.z, log2(max(r * u.back.w * 0.3, 1.0)));
    var sum = vec3(0.0);
    for (var i = 0; i < 32; i++) {
        let a = f32(i) * 2.399963;
        let o = vec2(cos(a), sin(a)) * sqrt((f32(i) + 0.5) / 32.0) * r * u.size.zw * u.back.xy;
        let s = textureSampleLevel(t_back, smp, q + o, lod).rgb;
        sum += s * s;
    }
    return sqrt(sum / 32.0);
}

@fragment fn fs_grade(v: V) -> @location(0) vec4<f32> {
    let base = tex(t_base, v.uv).rgb;
    let half_c = tex(t_half, v.uv).rgb;
    let m = tex(t_mask, v.uv); let m1 = tex(t_m1, v.uv); let m2 = tex(t_m2, v.uv);
    let ga = tex(t_ab_a, v.uv).rgb; let gb = tex(t_ab_b, v.uv).rgb;
    let skin = skin_at(v.uv, m, m1, m2);
    // Thay nền giữ lại mọi người; làm mờ thì chỉ giữ người đang được lấy nét.
    let who = people(v.uv);
    let masc = who.y; let makeup = who.z;
    let person = select(m.b * who.x, m.b, u.look.y > 0.5);
    var glow = tex(t_glow, v.uv);

    // --- Tách tần số: nền (guided) + trung tần (mụn, loang) + cao tần (lỗ chân lông, lông tơ)
    let g = ga * luma(half_c) + gb;
    let mid = half_c - g; let fine = base - half_c;
    let sm = P(P_SMOOTH) * skin * (1.0 - 0.45 * masc); let bl = P(P_BLEMISH) * skin * (1.0 - 0.1 * masc);
    // Khuyết điểm luôn TỐI hơn da xung quanh => bóp phần âm mạnh hơn, giữ bắt sáng.
    let dark = smoothstep(0.0, 0.035, -luma(mid));
    let keep_mid = clamp(1.0 - sm * 0.92 - bl * (0.25 + 0.75 * dark), 0.0, 1.0);
    let keep_fine = mix(1.0 - 0.9 * sm, 1.0, P(P_TEXTURE)) * (1.0 - 0.25 * bl * dark);
    var c = max(g + mid * keep_mid + fine * keep_fine, vec3(0.0));

    var lab = oklab(to_lin(c));
    let low4 = tex(t_low, v.uv);
    let has_low = smoothstep(0.02, 0.15, low4.a);
    let low = oklab(to_lin(low4.rgb / max(low4.a, 1e-4)));
    let gl = oklab(to_lin(g)).x;

    // --- Đều màu, quầng thâm
    // Chênh nhỏ = loang màu (san); chênh lớn = râu, bóng khối, nốt ruồi (giữ nguyên).
    let dl = low.x - gl;
    let near = exp(-dl * dl / 0.0072);
    let ev = P(P_EVEN) * skin * has_low * near * (1.0 - 0.25 * masc);
    lab = vec3(lab.x + dl * ev * 0.5, mix(lab.yz, low.yz, ev * 0.62));
    let ue = P(P_UNDEREYE) * m2.g * has_low * (1.0 - m1.g) * exp(-dl * dl / 0.03);
    lab = vec3(lab.x + max(dl, 0.0) * ue * 0.75, mix(lab.yz, low.yz, ue * 0.5));

    // --- Trắng sáng, hồng hào: theo tông da thật của từng người, không kéo mọi người về một màu
    let tone = smoothstep(0.42, 0.78, mix(gl, low.x, has_low));
    let wh = P(P_WHITEN) * skin * mix(0.28, 1.0, tone) * (1.0 - 0.65 * masc);
    lab.x = 1.0 - pow(max(1.0 - lab.x, 0.0), 1.0 + 0.55 * wh);
    lab = vec3(lab.x, lab.yz * (1.0 - 0.16 * wh * tone));
    let ro = P(P_ROSY) * skin * mix(0.6, 1.0, tone) * (1.0 - 0.6 * masc);
    lab += vec3(0.004, 0.026, -0.002) * ro;

    // --- Trang điểm
    let ct = P(P_CONTOUR) * m2.a * skin * makeup;
    lab = vec3(lab.x * (1.0 - 0.17 * ct), lab.yz * (1.0 + 0.15 * ct));
    let bu = P(P_BLUSH) * m2.b * skin * mix(0.5, 1.0, tone) * near * makeup * (1.0 - 0.92 * masc);
    lab += vec3(-0.012, 0.078, 0.010) * bu;
    let lp = P(P_LIP) * m1.r * makeup * (1.0 - 0.92 * masc);
    // Giữ nguyên độ bóng/nếp môi (chênh sáng cục bộ), chỉ dời nền màu về màu son.
    let lip_l = lab.x + (u.lip.x - 0.62) * 0.55;
    lab = mix(lab, vec3(lip_l, u.lip.yz * (0.55 + 0.75 * lab.x)), lp * 0.85);
    let br = P(P_BROW) * m1.b * makeup * (1.0 + 0.3 * masc) * (1.0 - smoothstep(0.42, 0.78, lab.x));
    lab.x *= 1.0 - 0.38 * br;
    let ey = P(P_EYELIGHT) * m1.g * (1.0 - 0.4 * masc);
    lab = vec3(lab.x + ey * ((lab.x - 0.42) * 0.34 + 0.035), lab.yz * (1.0 + 0.12 * ey));
    let th = P(P_TEETH) * m1.a * smoothstep(0.42, 0.62, lab.x);
    lab = vec3(lab.x + 0.075 * th, lab.y * (1.0 - 0.45 * th), lab.z * (1.0 - 0.75 * th));
    c = to_srgb(oklab_inv(lab));

    // --- Nền
    var soft_l = gl; // độ sáng đã làm mượt của thứ đang hiện ở điểm này
    if (u.misc.z > 0.5) {
        var bg = c;
        if (P(P_BGBLUR) > 0.0 || u.bg.w > 0.0 || u.look.y > 0.5) {
            let q = tex(t_bg, v.uv);
            // Gần biên người có thể không còn mẫu nền: lùi về ảnh gốc.
            let ok = smoothstep(0.002, 0.03, q.a);
            bg = mix(c, sqrt(max(q.rgb / max(q.a, 1e-4), vec3(0.0))), ok);
            // Mép tóc lẫn màu nền cũ: trừ phần nền ra để không còn viền sáng/tối quanh người.
            let fg = clamp((c - (1.0 - m.b) * bg) / max(m.b, 0.3), vec3(0.0), vec3(1.0));
            c = mix(c, fg, ok * smoothstep(0.02, 0.3, m.b));
        }
        if (u.look.y > 0.5) {
            let d = (v.uv - vec2(0.5, 0.42)) * vec2(1.0, 0.8);
            bg = u.bg.rgb * (1.03 - 0.22 * dot(d, d));
            if (u.look.y > 1.5) { bg = backdrop(v.uv); }
        }
        var bl2 = oklab(to_lin(bg));
        bl2 = vec3(bl2.x, bl2.yz * (1.0 + P(P_BGSAT)));
        bg = to_srgb(oklab_inv(bl2) * exp2(P(P_BGDIM) * 1.6));
        if (u.look.y > 0.5) {
            // Ánh sáng của phông cũ không được hắt lên nền mới.
            soft_l = mix(oklab(to_lin(bg)).x, gl, person);
            glow = mix(vec4(bg, 0.0), glow, person);
        }
        c = mix(bg, c, person);
    }

    // --- Màu toàn cục
    var lin = to_lin(c);
    let t = P(P_TEMP); let ti = P(P_TINT);
    lin *= vec3(1.0 + 0.24 * t + 0.07 * ti, 1.0 - 0.13 * ti, 1.0 - 0.32 * t + 0.07 * ti);
    // Vùng sáng/tối theo độ sáng ĐÃ LÀM MƯỢT => không mất tương phản chi tiết.
    let zone = mix(soft_l, oklab(to_lin(glow.rgb)).x, 0.35);
    let ev2 = P(P_EXPOSURE) * 1.4 + P(P_SHADOW) * 1.1 * (1.0 - smoothstep(0.12, 0.62, zone)) + P(P_HIGHLIGHT) * 0.9 * smoothstep(0.55, 0.98, zone);
    lin *= exp2(ev2);
    c = to_srgb(lin);
    // Vai mềm trên 0.85 thay cho cháy sáng cụt.
    c = select(c, 0.85 + 0.15 * (1.0 - exp(-(c - 0.85) / 0.15)), (c > vec3(0.85)) & vec3(ev2 > 0.001));
    c = clamp(c, vec3(0.0), vec3(1.0));
    let con = P(P_CONTRAST);
    let sc = c * c * (3.0 - 2.0 * c);
    c = select(mix(c, 0.5 + (c - 0.5) * 0.55, -con), mix(c, sc, con * 0.9), con >= 0.0);

    // --- Hào quang + quầng phim (trước LUT để ăn theo màu phim)
    let gw = clamp(P(P_GLOW) * 0.7 + u.fx.w, 0.0, 1.0);
    c = mix(c, 1.0 - (1.0 - c) * (1.0 - glow.rgb * glow.rgb * 0.55), gw) * (1.0 - 0.03 * gw);
    c = mix(c, glow.rgb, gw * 0.16);
    c += vec3(0.34, 0.09, 0.02) * glow.a * u.fx.y * (1.0 - luma(c) * 0.7);

    lab = oklab(to_lin(c));
    let cl = P(P_CLARITY);
    lab.x += clamp(lab.x - oklab(to_lin(glow.rgb)).x, -0.2, 0.2) * cl * 0.42 * (1.0 - 0.6 * skin);
    let ch = length(lab.yz);
    let vib = P(P_VIBRANCE) * (1.0 - smoothstep(0.04, 0.2, ch)) * (1.0 - 0.5 * skin);
    lab = vec3(lab.x, lab.yz * max(1.0 + P(P_SATURATION) + vib, 0.0));
    lab.x = mix(lab.x, 0.16 + lab.x * 0.82, P(P_FADE) * 0.9);
    c = clamp(to_srgb(oklab_inv(lab)), vec3(0.0), vec3(1.0));

    if (u.look.x > 0.0) {
        let k = textureSampleLevel(t_lut, smp, c * (32.0 / 33.0) + 0.5 / 33.0, 0.0).rgb;
        c = mix(c, k, u.look.x);
    }
    return vec4(c, skin);
}

// ------------------------------------------------------------------ 8. chỉnh dáng + nét + hạt phim
fn warp(p0: vec2<f32>) -> vec2<f32> {
    var p = p0;
    for (var i = 0u; i < u32(u.misc.y); i++) {
        let a = u.warp[i * 2u]; let m = u.warp[i * 2u + 1u];
        let d = p - a.xy; let r2 = a.z * a.z; let d2 = dot(d, d);
        if (d2 >= r2) { continue; }
        let k = 1.0 - d2 / r2;
        if (a.w < 0.5) { p -= m.xy * k * k; }          // đẩy vùng theo vector
        else { p = a.xy + d * (1.0 - m.x * k * k); }  // phóng (m>0) / thu (m<0)
    }
    return p;
}
fn catmull(uv: vec2<f32>) -> vec4<f32> {
    let p = uv * u.size.xy; let c = floor(p - 0.5) + 0.5; let f = p - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f)); let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2; let s = u.size.zw;
    let t0 = (c - 1.0) * s; let t3 = (c + 2.0) * s; let t12 = (c + w2 / w12) * s;
    var r = tex(t_graded, t12) * w12.x * w12.y;
    r += tex(t_graded, vec2(t12.x, t0.y)) * w12.x * w0.y + tex(t_graded, vec2(t0.x, t12.y)) * w0.x * w12.y;
    r += tex(t_graded, vec2(t3.x, t12.y)) * w3.x * w12.y + tex(t_graded, vec2(t12.x, t3.y)) * w12.x * w3.y;
    let ws = w12.x * w12.y + w12.x * w0.y + w0.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return r / ws;
}
@fragment fn fs_final(v: V) -> @location(0) vec4<f32> {
    let p0 = v.uv * u.size.xy; let p = warp(p0);
    let uv = p * u.size.zw;
    var s: vec4<f32>;
    if (dot(p - p0, p - p0) > 1e-4) { s = catmull(uv); } else { s = tex(t_graded, uv); }
    var c = s.rgb;
    let sh = (P(P_SHARPEN) + 0.7 * u.bg.w * focus_face(uv)) * (1.0 - 0.7 * s.a);
    if (sh > 0.0) {
        // Bán kính theo độ phân giải để 4K và 720p nét như nhau.
        let e = u.size.zw * clamp(u.size.y / 1080.0, 0.75, 2.0);
        let a = tex(t_graded, uv + vec2(e.x, 0.0)).rgb; let d = tex(t_graded, uv - vec2(e.x, 0.0)).rgb;
        let f = tex(t_graded, uv + vec2(0.0, e.y)).rgb; let h = tex(t_graded, uv - vec2(0.0, e.y)).rgb;
        let lo = min(c, min(min(a, d), min(f, h))); let hi = max(c, max(max(a, d), max(f, h)));
        let diff = luma(c - (a + d + f + h) * 0.25);
        // Bỏ qua nhiễu li ti, chặn viền trắng.
        let k = diff * smoothstep(0.002, 0.012, abs(diff));
        c = clamp(c + k * sh * 2.6, lo - 0.035, hi + 0.035);
    }
    let so = P(P_SOFT);
    if (so > 0.0) { c = disc(t_graded, uv, so * so * 0.03 * u.size.y + so * 2.0, 40, hash(v.pos.xy) * 6.28).rgb; }
    let vg = P(P_VIGNETTE) * 0.8 + u.fx.z;
    if (vg > 0.0) {
        let d = (v.uv - 0.5) * vec2(1.0, 0.9);
        c *= 1.0 - vg * smoothstep(0.16, 0.95, dot(d, d) * 2.2);
    }
    let gr = P(P_GRAIN) * 0.8 + u.fx.x;
    if (gr > 0.0) {
        // Hạt cỡ ~1.5 px, mạnh nhất ở trung gian như phim thật.
        let q = v.pos.xy / clamp(u.size.y / 900.0, 0.8, 3.0) + u.misc.x * 61.7;
        let i = floor(q); let f = fract(q); let w = f * f * (3.0 - 2.0 * f);
        let n = mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), w.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + 1.0), w.x), w.y) + hash(q * 1.7) * 0.6 - 0.8;
        let l = luma(c);
        c += n * gr * 0.16 * (0.25 + 3.0 * l * (1.0 - l));
    }
    c += (hash(v.pos.xy + 0.5) - 0.5) / 255.0;
    return vec4(clamp(c, vec3(0.0), vec3(1.0)), 1.0);
}

// ------------------------------------------------------------------ 9. phụ kiện AR
@vertex fn vs_ar(@location(0) p: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) alpha: f32) -> FV {
    return FV(vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), uv, vec4(alpha), vec4(0.0));
}
@fragment fn fs_ar(v: FV) -> @location(0) vec4<f32> { return textureSample(t_a, smp, v.loc) * v.a.x; }
