use std::{env, fs, path::PathBuf};

fn main() {
    let source = "../../app/ui/lang/en/LC_MESSAGES/photobooth.po";
    println!("cargo:rerun-if-changed={source}");
    let lang = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("lang");
    let messages = lang.join("en/LC_MESSAGES");
    fs::create_dir_all(&messages).unwrap();
    fs::copy(source, messages.join("ui-preview.po")).unwrap();

    slint_build::compile_with_config(
        "../../app/ui/app.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent".into())
            .with_bundled_translations(lang)
            .with_default_translation_context(slint_build::DefaultTranslationContext::None),
    )
    .unwrap();
}
