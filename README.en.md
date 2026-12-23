<div align="center">

<img src="assets/brand/app-icon.svg" width="96" alt="">

# Mây Booth

A photo booth for Windows with AI beauty, color filters, AR props and festive frames, live on your camera.

[![Release](https://img.shields.io/github/v/release/D-Jukie/maybooth?label=release&color=ff6685)](https://github.com/D-Jukie/maybooth/releases/latest) [![MIT license](https://img.shields.io/badge/license-MIT-ff6685)](LICENSE) ![Windows 10, 11](https://img.shields.io/badge/Windows-10%20%7C%2011-ff6685)

[**Download**](https://github.com/D-Jukie/maybooth/releases/latest) · [Tiếng Việt](README.md)

<img src="docs/images/booth.en.webp" alt="Camera screen with AR cat ears on two faces">

</div>

## Features

- **Beauty for each person:** skin smoothing and makeup for each face, with focus that adapts to the group.
- **34 color filters**, with automatic color correction for ambient light.
- **AR and backgrounds:** cat ears, glasses, crowns; blur the background or replace it with your own image.
- **Effect library:** press **+** to download new filters, AR props and poses without reinstalling the app.
- **26 photo frames** for Tết, Christmas, the Mid-Autumn Festival and birthdays, plus stickers and text.
- **Hands-free shooting:** set the timer, then show an OK sign to start the countdown; includes pose ideas for 1 to 6 people.
- **Frame from your PC:** zoom and turn the camera inside the app with DJI Pocket 4 and other supported cameras.
- **Works on slower PCs:** the preview lowers its resolution when the graphics card falls behind; photos stay at full resolution.
- **Private:** photos are processed on your PC and never uploaded.

![Five photo strips with Christmas, Tết, birthday, Valentine and Y2K frames](docs/images/strips.webp)

![Editor with a Tết frame and stickers](docs/images/editor.en.webp)

![Zoom and turn panel on the camera screen](docs/images/framing.en.webp)

## Install

Download the `.msi` from the [latest release](https://github.com/D-Jukie/maybooth/releases/latest) and open it. No administrator rights needed. When a new version is out, the app lets you know so you can download and install it from there.

Requires 64-bit Windows 10 or 11 (x86_64), a graphics card with DirectX 12 and a camera. Available in Vietnamese and English.

> The installer isn't code-signed yet, so Windows SmartScreen may show a warning. Choose **More info > Run anyway** to continue.

## Build from source

You need [rustup](https://rustup.rs) and the `ucrt-x86_64` build of [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw/releases), with its `bin` folder in your `PATH`. AI models and runtime libraries are included in the repository.

```powershell
git clone https://github.com/D-Jukie/maybooth.git
cd maybooth
rustup toolchain install stable-x86_64-pc-windows-gnullvm
$env:PATH = "$PWD\installer\vc;$env:PATH"
cargo +stable-x86_64-pc-windows-gnullvm run --release -p photobooth
```

Built with [Slint](https://slint.dev), [wgpu](https://wgpu.rs) and [ONNX Runtime](https://onnxruntime.ai). See the [architecture notes](docs/ARCHITECTURE.md) (Vietnamese) for code layout, packaging and releases.

## Contributing

Report bugs or suggest features in [Issues](https://github.com/D-Jukie/maybooth/issues). Pull requests are welcome.

You can add filters, AR items or poses to the Effect library without writing code, and your name appears in the app. See the [contributing guide](CONTRIBUTING.en.md).

## License

[MIT](LICENSE) © 2026 D-Jukie. Third-party components keep their own licenses, see [THIRD-PARTY.txt](THIRD-PARTY.txt).

<sub>People in the screenshots are AI-generated, from the [SFHQ](https://github.com/SelfishGene/SFHQ-dataset) dataset (MIT).</sub>
