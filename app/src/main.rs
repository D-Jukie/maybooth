#![windows_subsystem = "windows"]
slint::include_modules!();

mod app;
mod installer;
#[cfg(feature = "selftest")]
mod selftest;
mod store;

use anyhow::{Context, Result};
use slint::ComponentHandle;
use std::path::PathBuf;

/// Thư mục chứa `assets` + `runtime`: cạnh file exe khi phát hành, thư mục dự án khi phát triển.
fn root_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    exe.ancestors()
        .skip(1)
        .find(|d| d.join("assets/models").is_dir() && d.join("runtime/onnxruntime.dll").is_file())
        .map(PathBuf::from)
        .context("Thiếu thư mục assets hoặc runtime cạnh ứng dụng. Hãy giải nén lại đầy đủ.")
}

fn run() -> Result<()> {
    let root = root_dir()?;
    let gpu = pb_engine::gpu::Gpu::new().context("Không khởi tạo được card đồ hoạ (cần DirectX 12)")?;
    // Giao diện và bộ xử lý ảnh dùng chung một thiết bị GPU: khung hình không phải chép về RAM.
    slint::BackendSelector::new()
        .require_wgpu_30(slint::wgpu_30::WGPUConfiguration::Manual {
            instance: gpu.instance.clone(),
            adapter: gpu.adapter.clone(),
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
        })
        .select()?;
    let ui = AppWindow::new()?;
    app::start(&ui, gpu, root);
    ui.run()?;
    if let Some(e) = app::startup_error() {
        return Err(e);
    }
    app::shutdown();
    pb_engine::terminate()
}

fn main() {
    std::panic::set_hook(Box::new(|p| {
        let dir = store::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("error.log"), format!("{p}\n{}", std::backtrace::Backtrace::force_capture()));
        eprintln!("{p}");
    }));
    pb_engine::lang::set_english(store::Store::load().language == "en");
    if installer::run_if_asked() {
        return;
    }
    if let Err(e) = run() {
        eprintln!("{e:#}");
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Mây Booth").set_description(pb_engine::lang::error(&e)).show();
        std::process::exit(1);
    }
}
