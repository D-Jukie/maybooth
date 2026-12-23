//! Static, embedded GLB 2.0. All ranges are checked before iterating or allocating.
use super::{
    Fit, Mesh, Model3d, V, Vertex,
    pose::{Y, Z},
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

const LIMIT: usize = 2 * 1024 * 1024;
const VERTICES: usize = 60_000;
// Also bound expansion from repeated references to a single index accessor.
const INDICES: usize = 6 * VERTICES * 4;
const FLOAT: u32 = 5126;
const BYTE: u32 = 5121;
const SHORT: u32 = 5123;
const UINT: u32 = 5125;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Doc {
    asset: Asset,
    buffers: [Buffer; 1],
    buffer_views: Vec<View>,
    accessors: Vec<Accessor>,
    #[serde(default)]
    materials: Vec<Material>,
    meshes: Vec<Geometry>,
    nodes: Vec<Node>,
    scene: Option<usize>,
    #[serde(default)]
    scenes: Vec<Scene>,
    #[serde(default)]
    extensions_required: Vec<String>,
}
#[derive(Deserialize)]
struct Asset {
    version: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Buffer {
    byte_length: usize,
    uri: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    buffer_view: usize,
    #[serde(default)]
    byte_offset: usize,
    count: usize,
    component_type: u32,
    r#type: String,
    #[serde(default)]
    normalized: bool,
    sparse: Option<serde::de::IgnoredAny>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Material {
    #[serde(default)]
    pbr_metallic_roughness: Pbr,
    extras: Option<serde_json::Value>,
    alpha_mode: Option<String>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pbr {
    base_color_factor: Option<[f32; 4]>,
    metallic_factor: Option<f32>,
    roughness_factor: Option<f32>,
}
#[derive(Deserialize)]
struct Geometry {
    primitives: Vec<Primitive>,
}
#[derive(Deserialize)]
struct Primitive {
    attributes: Attributes,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u32>,
}
#[derive(Deserialize)]
#[serde(rename_all = "UPPERCASE")]
struct Attributes {
    position: usize,
    normal: Option<usize>,
    color_0: Option<usize>,
}
#[derive(Deserialize)]
struct Scene {
    #[serde(default)]
    nodes: Vec<usize>,
}
#[derive(Deserialize)]
struct Node {
    #[serde(default)]
    children: Vec<usize>,
    mesh: Option<usize>,
    matrix: Option<[f32; 16]>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
}

#[derive(Clone, Copy)]
struct Transform([V; 3], V);
impl Transform {
    fn vector(self, V(x, y, z): V) -> V {
        self.0[0] * x + self.0[1] * y + self.0[2] * z
    }
    fn child(self, node: &Node) -> Result<Self> {
        let (basis, offset) = if let Some(m) = node.matrix {
            ensure!(
                node.translation.is_none()
                    && node.rotation.is_none()
                    && node.scale.is_none()
                    && [m[3], m[7], m[11], m[15]] == [0., 0., 0., 1.],
                "invalid affine matrix"
            );
            let column = |i: usize| V(m[i], m[i + 1], m[i + 2]);
            ([column(0), column(4), column(8)], column(12))
        } else {
            let [x, y, z, w] = node.rotation.unwrap_or([0., 0., 0., 1.]);
            let q = V(x, y, z);
            ensure!((q.dot(q) + w * w - 1.).abs() < 0.001, "invalid quaternion");
            let rotate = |u: V| u + q.cross(u * w + q.cross(u)) * 2.;
            let [sx, sy, sz] = node.scale.unwrap_or([1.; 3]);
            let [tx, ty, tz] = node.translation.unwrap_or_default();
            ([rotate(V(sx, 0., 0.)), rotate(Y * sy), rotate(Z * sz)], V(tx, ty, tz))
        };
        let next = Self(basis.map(|u| self.vector(u)), self.1 + self.vector(offset));
        ensure!(next.0.into_iter().chain([next.1]).all(|v| v.len().is_finite()), "invalid transform");
        Ok(next)
    }
}

struct Stream<'a> {
    bytes: &'a [u8],
    count: usize,
    stride: usize,
    ty: u32,
    dim: usize,
}
impl Stream<'_> {
    // The typed accessor and the complete last element were validated in stream().
    fn row(&self, i: usize) -> &[u8] {
        &self.bytes[i * self.stride..]
    }
    fn index(&self, i: usize) -> usize {
        let b = self.row(i);
        match self.ty {
            BYTE => b[0] as usize,
            SHORT => u16::from_le_bytes([b[0], b[1]]) as usize,
            _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
        }
    }
    fn component(&self, i: usize, j: usize) -> f32 {
        let b = self.row(i);
        match self.ty {
            BYTE => b[j] as f32 / 255.,
            SHORT => u16::from_le_bytes([b[j * 2], b[j * 2 + 1]]) as f32 / 65535.,
            _ => {
                let k = j * 4;
                f32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]])
            }
        }
    }
    fn vec3(&self, i: usize) -> V {
        V(self.component(i, 0), self.component(i, 1), self.component(i, 2))
    }
}
enum Usage {
    Vector,
    Color,
    Index,
}
fn at<T>(v: &[T], i: usize) -> Result<&T> {
    v.get(i).context("bad GLB reference")
}
impl Doc {
    fn stream<'a>(&self, bin: &'a [u8], id: usize, usage: Usage) -> Result<Stream<'a>> {
        let a = at(&self.accessors, id)?;
        let view = at(&self.buffer_views, a.buffer_view)?;
        let ty = a.component_type;
        let size = match ty {
            BYTE => 1,
            SHORT => 2,
            UINT | FLOAT => 4,
            _ => bail!("bad component"),
        };
        let dim = match a.r#type.as_str() {
            "SCALAR" => 1,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => bail!("bad type"),
        };
        let valid = match usage {
            Usage::Index => dim == 1 && ty != FLOAT && !a.normalized && view.byte_stride.is_none(),
            Usage::Vector => dim == 3 && ty == FLOAT && !a.normalized,
            Usage::Color => {
                dim >= 3
                    && match ty {
                        FLOAT => !a.normalized,
                        BYTE | SHORT => a.normalized,
                        _ => false,
                    }
            }
        };
        ensure!(valid && a.sparse.is_none() && a.count > 0 && a.count <= INDICES, "invalid accessor");
        let width = dim * size;
        let stride = view.byte_stride.unwrap_or(width);
        ensure!(stride >= width && (view.byte_stride.is_none() || (stride <= 252 && stride % 4 == 0)), "invalid stride");
        ensure!(
            a.byte_offset <= view.byte_length
                && a.byte_offset % size == 0
                && view.byte_offset % size == 0
                && (a.count - 1) * stride + width <= view.byte_length - a.byte_offset,
            "invalid range"
        );
        Ok(Stream {
            bytes: &bin[view.byte_offset + a.byte_offset..view.byte_offset + view.byte_length],
            count: a.count,
            stride,
            ty,
            dim,
        })
    }
}

fn kind(m: &Material) -> Result<u8> {
    let k = m.extras.as_ref().and_then(|x| x.get("kind")).map(|s| s.as_str().context("bad kind")).transpose()?;
    Ok(match k.unwrap_or("solid") {
        "solid" => 1,
        "cloth" => 2,
        "wool" => 3,
        "glow" => 4,
        "glass-tint" => 5,
        "glass-dark" => 6,
        "glass-clear" => 7,
        "gem" => 8,
        "straw" => 9,
        "petal" => 10,
        "band" => 14,
        "fur" | "fur-up" => 15,
        "fur-down" => 16,
        "fur-long" => 17,
        "fur-short" => 18,
        _ => bail!("unsupported material kind"),
    })
}
fn byte(x: f32) -> u8 {
    (x * 255.).round() as u8
}
fn srgb(x: f32) -> u8 {
    byte(if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1. / 2.4) - 0.055 })
}

#[derive(Default)]
struct Output {
    mesh: Mesh,
    fur: Vec<u32>,
    glass: Vec<u32>,
    vertices: usize,
}
impl Output {
    fn add(&mut self, doc: &Doc, bin: &[u8], t: Transform, prim: &Primitive) -> Result<()> {
        ensure!(prim.mode.unwrap_or(4) == 4, "expected TRIANGLES");
        let attr = &prim.attributes;
        let pos = doc.stream(bin, attr.position, Usage::Vector)?;
        let norm = attr.normal.map(|i| doc.stream(bin, i, Usage::Vector)).transpose()?;
        let color = attr.color_0.map(|i| doc.stream(bin, i, Usage::Color)).transpose()?;
        let indices = prim.indices.map(|i| doc.stream(bin, i, Usage::Index)).transpose()?;
        let count = indices.as_ref().map_or(pos.count, |s| s.count);
        let mesh = &mut self.mesh;
        ensure!(
            count % 3 == 0
                && count + mesh.i.len() + self.fur.len() + self.glass.len() - mesh.skull as usize <= INDICES
                && self.vertices + pos.count <= VERTICES
                && norm.iter().chain(&color).all(|s| s.count == pos.count),
            "bad geometry count"
        );
        self.vertices += pos.count;
        let default = Material::default();
        let mat = prim.material.map(|i| at(&doc.materials, i)).transpose()?.unwrap_or(&default);
        let k = kind(mat)?;
        let pbr = &mat.pbr_metallic_roughness;
        let base = pbr.base_color_factor.unwrap_or([1.; 4]);
        let metal = pbr.metallic_factor.unwrap_or(1.);
        let rough = pbr.roughness_factor.unwrap_or(1.);
        ensure!(base.into_iter().chain([metal, rough]).all(|x| (0.0..=1.).contains(&x)), "bad PBR factor");
        let blend = match mat.alpha_mode.as_deref() {
            Some("BLEND") => true,
            Some("OPAQUE") | None => (5..=7).contains(&k),
            _ => bail!("unsupported alpha mode"),
        };
        let [x, y, z] = t.0;
        let det = x.dot(y.cross(z));
        ensure!(det != 0. && det.is_finite(), "singular matrix");
        // Cofactor / determinant, including non-uniform scaling and reflection.
        let normal_matrix = Transform([y.cross(z), z.cross(x), x.cross(y)], V::default());
        let start = mesh.v.len();
        for i in 0..pos.count {
            let p = t.vector(pos.vec3(i)) + t.1;
            ensure!(p.dot(p) <= 4., "vertex outside radius 2");
            let n = if let Some(s) = &norm {
                let a = normal_matrix.vector(s.vec3(i)) * det.signum();
                ensure!(a.len().is_finite() && a.len() > 0., "bad normal");
                a.unit()
            } else {
                V::default()
            };
            let mut rgba = base;
            if let Some(c) = &color {
                for (j, v) in rgba.iter_mut().enumerate().take(c.dim) {
                    let f = c.component(i, j);
                    ensure!((0.0..=1.).contains(&f), "bad color");
                    *v *= f;
                }
            }
            let [r, g, b, a] = rgba;
            mesh.v.push(Vertex {
                p,
                n,
                color: [srgb(r), srgb(g), srgb(b), byte(rough)],
                props: [byte(metal), k, if blend { 255 - byte(a) } else { 0 }, 1],
            });
        }
        let dst = if k >= 15 {
            &mut self.fur
        } else if blend {
            &mut self.glass
        } else {
            &mut mesh.i
        };
        for j in (0..count).step_by(3) {
            let mut tri: [usize; 3] = std::array::from_fn(|a| indices.as_ref().map_or(j + a, |s| s.index(j + a)));
            ensure!(tri.iter().all(|&a| a < pos.count), "invalid triangle index");
            if det < 0. {
                tri.swap(1, 2)
            }
            let ids = tri.map(|a| start + a);
            if norm.is_none() {
                let [a, b, c] = ids.map(|i| mesh.v[i].p);
                let n = (b - a).cross(c - a);
                for i in ids {
                    mesh.v[i].n = mesh.v[i].n + n;
                }
            }
            dst.extend(ids.map(|a| a as u32));
        }
        if norm.is_none() {
            for v in &mut mesh.v[start..] {
                v.n = v.n.unit();
            }
        }
        Ok(())
    }
}

fn number(data: &[u8]) -> Result<usize> {
    Ok(u32::from_le_bytes(data.get(..4).context("truncated GLB")?.try_into()?) as usize)
}
fn chunk<'a>(file: &mut &'a [u8], tag: &[u8; 4]) -> Result<&'a [u8]> {
    let n = number(file)?;
    ensure!(file.get(4..8) == Some(tag) && n % 4 == 0 && n <= file.len() - 8, "invalid chunk");
    let (bytes, rest) = file[8..].split_at(n);
    *file = rest;
    Ok(bytes)
}
pub(super) fn load(file: &[u8], fit: Fit) -> Result<Model3d> {
    ensure!(
        (28..=LIMIT).contains(&file.len()) && &file[..8] == b"glTF\x02\0\0\0" && number(&file[8..])? == file.len(),
        "invalid GLB header"
    );
    let mut rest = &file[12..];
    let doc: Doc = serde_json::from_slice(chunk(&mut rest, b"JSON")?)?;
    let bin = chunk(&mut rest, b"BIN\0")?;
    let buf = &doc.buffers[0];
    ensure!(
        rest.is_empty()
            && doc.asset.version == "2.0"
            && doc.extensions_required.is_empty()
            && buf.uri.is_none()
            && buf.byte_length <= bin.len()
            && bin.len() - buf.byte_length <= 3,
        "unsupported GLB"
    );
    let bin = &bin[..buf.byte_length];
    for view in &doc.buffer_views {
        ensure!(
            view.buffer == 0
                && view.byte_offset <= bin.len()
                && view.byte_length > 0
                && view.byte_length <= bin.len() - view.byte_offset,
            "invalid buffer view"
        );
    }
    let mut out = Output { mesh: Mesh::occluder(fit == Fit::Hat, fit == Fit::Headband), ..Default::default() };
    let mut child = vec![false; doc.nodes.len()];
    for node in &doc.nodes {
        for &i in &node.children {
            ensure!(!*at(&child, i)?, "multiple parents");
            child[i] = true;
        }
    }
    let root = Transform([V(1., 0., 0.), -Y, -Z], V::default());
    let mut stack = Vec::new();
    if doc.scenes.is_empty() && doc.scene.is_none() {
        stack.extend(child.iter().enumerate().filter(|(_, c)| !**c).map(|(i, _)| (i, root)));
    } else {
        for &i in &at(&doc.scenes, doc.scene.unwrap_or(0))?.nodes {
            ensure!(!*at(&child, i)?, "invalid root");
            stack.push((i, root));
        }
    }
    let mut seen = vec![false; child.len()];
    while let Some((i, parent)) = stack.pop() {
        ensure!(!seen[i], "duplicate node");
        seen[i] = true;
        let node = &doc.nodes[i];
        let t = parent.child(node)?;
        if let Some(id) = node.mesh {
            let geometry = at(&doc.meshes, id)?;
            ensure!(!geometry.primitives.is_empty(), "empty mesh");
            for prim in &geometry.primitives {
                out.add(&doc, bin, t, prim)?;
            }
        }
        stack.extend(node.children.iter().rev().map(|&j| (j, t)));
    }
    ensure!(out.vertices > 0 && (!doc.scenes.is_empty() || seen.iter().all(|&s| s)), "empty or cyclic scene");
    let mut mesh = out.mesh;
    mesh.fur = mesh.i.len() as u32;
    mesh.i.extend(out.fur);
    let transparent = mesh.i.len() as u32;
    mesh.i.extend(out.glass);
    Ok(Model3d { mesh, fit, transparent })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn build(doc: Value, bin: &[u8]) -> Vec<u8> {
        let mut j = serde_json::to_vec(&doc).unwrap();
        j.resize(j.len().next_multiple_of(4), b' ');
        let mut v = b"glTF\x02\0\0\0".to_vec();
        v.extend(((28 + j.len() + bin.len()) as u32).to_le_bytes());
        v.extend((j.len() as u32).to_le_bytes());
        v.extend(b"JSON");
        v.extend(j);
        v.extend((bin.len() as u32).to_le_bytes());
        v.extend(b"BIN\0");
        v.extend(bin);
        v
    }
    fn fixture() -> (Value, Vec<u8>) {
        let mut bin = Vec::new();
        for p in [[0f32, 0., 0.], [0.5, 0., 0.], [0., 0.5, 0.]] {
            bin.extend(bytemuck::bytes_of(&p));
            bin.extend([255, 128, 0, 255]);
        }
        bin.extend([0, 1, 2, 0]);
        (
            json!({
                "asset":{"version":"2.0"},"buffers":[{"byteLength":52}],
                "bufferViews":[{"buffer":0,"byteLength":48,"byteStride":16},{"buffer":0,"byteOffset":48,"byteLength":4}],
                "accessors":[
                    {"bufferView":0,"componentType":5126,"type":"VEC3","count":3},
                    {"bufferView":0,"byteOffset":12,"componentType":5121,"type":"VEC4","count":3,"normalized":true},
                    {"bufferView":1,"byteOffset":0,"componentType":5121,"type":"SCALAR","count":3}
                ],
                "materials":[{"extras":{"kind":"glass-clear"},"pbrMetallicRoughness":{"baseColorFactor":[0.5,1,1,1]}}],
                "meshes":[{"primitives":[{"attributes":{"POSITION":0,"COLOR_0":1},"indices":2,"material":0},{"attributes":{"POSITION":0}}]}],
                "nodes":[{"scale":[-1,1,1],"children":[1]},{"mesh":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0.25,0.25,0.25,1]}],
                "scenes":[{"nodes":[0]}],"scene":0
            }),
            bin,
        )
    }
    #[test]
    fn reflected_interleaved_scene() {
        fn shared<T: Send + Sync>() {}
        shared::<Model3d>();
        let (doc, bin) = fixture();
        let m = Model3d::load(&build(doc, &bin), Fit::Hat).unwrap();
        let i = m.transparent as usize;
        assert_eq!(i, m.mesh.skull as usize + 3);
        let a = m.mesh.i[i];
        assert_eq!(&m.mesh.i[i..], &[a, a + 2, a + 1]);
        let v = m.mesh.v[a as usize];
        assert_eq!(v.p.arr(), [-0.25; 3]);
        assert_eq!(v.n.arr(), [0., 0., -1.]);
        assert_eq!(v.color, [188, 188, 0, 255]);
        assert_eq!(v.props[1], 7);
    }
    #[test]
    fn wide_indices_colors_and_normal_transform() {
        for (color_ty, index_ty) in [(SHORT, SHORT), (FLOAT, UINT)] {
            let (mut doc, mut bin) = fixture();
            bin.truncate(48);
            for i in 0..3u32 {
                if index_ty == SHORT {
                    bin.extend((i as u16).to_le_bytes());
                } else {
                    bin.extend(i.to_le_bytes());
                }
            }
            doc["bufferViews"][1]["byteLength"] = json!(bin.len() - 48);
            doc["accessors"][2]["componentType"] = json!(index_ty);
            bin.resize(bin.len().next_multiple_of(4), 0);
            let offset = bin.len();
            for _ in 0..3 {
                bin.extend(bytemuck::bytes_of(&[1f32, 1., 0.]));
                if color_ty == SHORT {
                    bin.extend(bytemuck::bytes_of(&[65535u16, 32768, 0, 0]));
                } else {
                    bin.extend(bytemuck::bytes_of(&[1f32, 0.5, 0.]));
                }
            }
            let stride = (bin.len() - offset) / 3;
            doc["buffers"][0]["byteLength"] = json!(bin.len());
            doc["bufferViews"]
                .as_array_mut()
                .unwrap()
                .push(json!({"buffer":0,"byteOffset":offset,"byteLength":stride*3,"byteStride":stride}));
            doc["accessors"][1] = json!({"bufferView":2,"byteOffset":12,"componentType":color_ty,"type":"VEC3","count":3,"normalized":color_ty==SHORT});
            doc["accessors"].as_array_mut().unwrap().push(json!({"bufferView":2,"componentType":FLOAT,"type":"VEC3","count":3}));
            doc["meshes"][0]["primitives"][0]["attributes"]["NORMAL"] = json!(3);
            doc["nodes"][0]["scale"] = json!([2, 1, 1]);
            doc["nodes"][0]["rotation"] = json!([0, 0, 1, 0]);
            doc["nodes"][0]["translation"] = json!([0.1, 0, 0]);
            let model = load(&build(doc, &bin), Fit::Glasses).unwrap();
            let v = model.mesh.v[model.mesh.i[model.transparent as usize] as usize];
            assert_eq!(v.color, [188, 188, 0, 255]);
            assert!((v.n - V(-0.5, 1., 0.).unit()).len() < 1e-5);
            assert!((v.p - V(-0.4, 0.25, -0.25)).len() < 1e-5);
        }
    }
    #[test]
    fn malformed_and_truncated() {
        let (doc, bin) = fixture();
        let valid = build(doc.clone(), &bin);
        for i in 0..valid.len() {
            let mut truncated = valid[..i].to_vec();
            if i >= 12 {
                truncated[8..12].copy_from_slice(&(i as u32).to_le_bytes());
            }
            assert!(load(&truncated, Fit::Face).is_err());
        }
        let mut over = valid.clone();
        over.resize(LIMIT + 1, 0);
        assert!(load(&over, Fit::Face).is_err());
        for (path, bad) in [
            ("/nodes/0/children/0", 0),
            ("/nodes/1/mesh", 20),
            ("/scenes/0/nodes/0", 20),
            ("/accessors/0/count", 60001),
            ("/accessors/1/count", 2),
            ("/accessors/2/byteOffset", usize::MAX),
            ("/bufferViews/1/byteOffset", usize::MAX),
            ("/bufferViews/0/byteStride", 8),
            ("/bufferViews/0/byteLength", 43),
            ("/meshes/0/primitives/0/indices", 3),
        ] {
            let mut d = doc.clone();
            *d.pointer_mut(path).unwrap() = json!(bad);
            assert!(load(&build(d, &bin), Fit::Face).is_err(), "{path}");
        }
        for f in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2.1] {
            let mut b = bin.clone();
            b[..4].copy_from_slice(&f.to_le_bytes());
            assert!(load(&build(doc.clone(), &b), Fit::Face).is_err());
        }
        let mut b = bin.clone();
        b[49] = 3;
        assert!(load(&build(doc, &b), Fit::Face).is_err());
    }
    #[test]
    fn enforce_vertex_limit_even_with_valid_ranges() {
        let (mut d, _) = fixture();
        let n = 60003;
        d["buffers"][0]["byteLength"] = json!(n * 16);
        d["bufferViews"][0]["byteLength"] = json!(n * 16);
        d["accessors"][0]["count"] = json!(n);
        d["meshes"][0]["primitives"] = json!([{"attributes":{"POSITION":0}}]);
        let b = vec![0; n * 16];
        assert!(load(&build(d.clone(), &b), Fit::Face).is_err());
        d["accessors"][0]["count"] = json!(60000);
        assert!(load(&build(d, &b), Fit::Face).is_ok());
    }
}
