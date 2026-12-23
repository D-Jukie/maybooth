//! Xử lý ảnh tĩnh: still <root> <vào> <ra.png> [key=value ...] [filter=id] [bg=n] [backdrop=<ảnh>] [lip_color=n] [auto] [nam|nu|nomakeup] [matte=<model>|none]
use pb_engine::{ai::*, effects, filters, frame::Frame, geom::FaceGeom, gpu::*, params::Params, tone::Tone};
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(&a[0]);
    // filter=<id> nhận cả bộ lọc trong library/, để xem thử trước khi đưa lên.
    filters::set_extra(std::fs::read_dir(root.join("library/filters")).into_iter().flatten().flatten().filter_map(|e| {
        match effects::author(&e.path(), effects::Kind::Filters).and_then(|i| i.build(&e.path())) {
            Ok(effects::Effect::Filter(l)) => Some(l),
            _ => None,
        }
    }).collect());
    init_runtime(&root.join("runtime/onnxruntime.dll"))?;
    let m = |n: &str| root.join("assets/models").join(n);
    let (mut det, mut tr, mut seg) = (Detector::new(&m("face_yunet.onnx"))?, Tracker::new(&m("face_landmarks.onnx"))?, Segmenter::new(&m("selfie_multiclass.onnx"))?);
    let gpu = Gpu::new()?;
    let mut pl = Pipeline::new(&gpu.device, &gpu.queue, 1);
    let f = Frame::open(Path::new(&a[1]), 2560)?;
    let found = analyze_still(&mut det, &mut tr, &f)?;
    let mut faces: Vec<_> = found.iter().map(|x| FaceGeom::new(x, f.width as f32, false)).collect();
    pl.set_seg(&seg.run(&f, false)?);
    let (mut p, mut look, mut bg, mut lip, mut st, mut makeup) = (Params::neutral(), "none", 0, 0, 1.0, true);
    let mut matte = m("matting_large.onnx").to_string_lossy().into_owned();
    let mut back = None;
    for s in &a[3..] {
        match s.split_once('=') {
            None if s == "auto" => p.apply_auto(),
            None if s == "nam" => faces.iter_mut().for_each(|f| f.masc = 1.0),
            None if s == "nu" => faces.iter_mut().for_each(|f| f.masc = 0.0),
            None if s == "nomakeup" => makeup = false,
            Some(("matte", v)) => matte = v.into(),
            Some(("filter", v)) => look = v,
            Some(("strength", v)) => st = v.parse()?,
            Some(("bg", v)) => bg = v.parse()?,
            Some(("backdrop", v)) => back = Some(gpu.backdrop(v.into(), image::open(v)?.to_rgba8())),
            Some(("lip_color", v)) => lip = v.parse()?,
            Some((k, v)) => anyhow::ensure!(p.set(k, v.parse()?), "sai thông số {k}"),
            None => anyhow::bail!("không hiểu {s}"),
        }
    }
    if matte != "none" {
        pl.set_matte(Some(&Matting::new(Path::new(&matte), 4)?.run(&f, false)?));
    }
    let tone = Tone::analyze(&f, &found);
    println!("{} | {tone:?}", tone.note());
    let wb = tone.apply(&mut p);
    let widths: Vec<_> = faces.iter().map(|f| (0, f.width)).collect();
    let focus: Vec<f32> = pb_engine::engine::pick_focus(&widths, &[]).iter().map(|b| *b as u8 as f32).collect();
    println!("mặt rộng {:?}, nét {focus:?}", widths.iter().map(|w| w.1 as i32).collect::<Vec<_>>());
    let mut go = || pl.render(&Job { focus: &focus, look: filters::find(look), look_strength: st, lip_index: lip, bg_index: bg, backdrop: back.as_ref(), seg: true, wb, makeup, ..Job::new(&f, &faces, &p) });
    let mut t = go();
    if std::env::var_os("PB_BENCH").is_some() {
        let n = 200;
        let t0 = std::time::Instant::now();
        for _ in 0..n { t = go(); }
        let cpu = t0.elapsed().as_secs_f64() * 1e3 / n as f64;
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        println!("CPU ghi lệnh {cpu:.2} ms, tổng (đã xong GPU) {:.2} ms/khung {}x{} [{}]", t0.elapsed().as_secs_f64() * 1e3 / n as f64, f.width, f.height, gpu.adapter.get_info().name);
    }
    pl.read_back(&t)?.save(&a[2])?;
    Ok(())
}
