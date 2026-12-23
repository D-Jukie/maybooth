# Contributing to Mây Booth

[Tiếng Việt](CONTRIBUTING.md)

Report bugs or suggest features in [Issues](https://github.com/D-Jukie/maybooth/issues). For larger code changes, please open an issue first.

## Add an effect to the library

Filters, AR items and poses are only JSON and image files, no code needed. Once accepted, everyone can download them in the app, with your name on the card.

1. Fork the repo and create `library/filters/<id>`, `library/ar/<id>` or `library/poses/<id>`. Use lowercase letters, digits and hyphens for `<id>`, for example `dalat-sun`.
2. Write `item.json` and add the images. The format is in [docs/ASSETS.md](docs/ASSETS.md) (in Vietnamese, section "Thư viện hiệu ứng"). The easiest start is to copy an existing effect and change it.
3. Add your name if you like, up to 24 characters:

   ```json
   { "name": "Nắng Đà Lạt", "name_en": "Dalat Sun", "author": "Lan Anh", "cat": "natural", "temp": 0.08 }
   ```

4. Open a pull request. GitHub checks the format and file sizes automatically.

Keep each pull request to one effect or one themed set. Do not edit `library/library.json`: it is signed at release time. If you don't speak Vietnamese, use the English name for both fields and we will translate it.

### Check on your computer (optional)

Set up the tools as described under "Build from source" in the [README](README.en.md).

```powershell
scripts\library.ps1 -Check
cargo run --release -p pb-engine --example still -- . photo.jpg out.png filter=dalat-sun
```

The second command applies the filter to a photo so you can preview it.

### Requirements

- You made it yourself or have the right to share it. No characters, logos or brands that belong to others.
- No photos of real people, and nothing offensive or hateful.

## License

By opening a pull request, you agree to release your contribution under the project's [MIT license](LICENSE).
