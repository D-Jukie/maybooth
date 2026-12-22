use std::{env, path::PathBuf, process::Command};

fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("ui/lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("biên dịch giao diện Slint");
    println!("cargo:rerun-if-changed=app.ico");
    // Biểu tượng + thông tin phiên bản cho tệp exe. Thiếu windres thì vẫn dựng được, chỉ mất biểu tượng.
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let ico = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("app.ico");
    let rc = format!(
        "#pragma code_page(65001)\n1 ICON \"{}\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904B0\"\nBEGIN\nVALUE \"FileDescription\", \"May Booth\"\nVALUE \"ProductName\", \"May Booth\"\nVALUE \"FileVersion\", \"{v}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n",
        ico.display().to_string().replace('\\', "/"),
        n = v.replace('.', ",")
    );
    let (src, obj) = (out.join("app.rc"), out.join("app_res.o"));
    std::fs::write(&src, rc).unwrap();
    match Command::new("windres").arg(&src).arg("-O").arg("coff").arg("-o").arg(&obj).status() {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", obj.display()),
        _ => println!("cargo:warning=không có windres: exe sẽ không có biểu tượng"),
    }
}
