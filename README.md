# Dotflow Maker

Turn any picture into a printable **color-by-letter** sheet. The letters run in
flowing rows that follow the shapes in the picture. Each letter stands for one
of up to eight colors: color over each letter with a dot of the matching marker
and the picture appears.

![Dotflow Maker](docs/screenshot.png)

## Features

- **Up to 8 colors**, picked automatically from your picture. Click a color to
  match it to your own marker, and rename it for the printed key.
- **Flowing contours**: letters follow the edges of each color area, and
  smaller letters fill the gaps (or switch to a straight grid).
- **Exactly two letter sizes**, with an adjustable size for the small ones.
- **Made for markers**: adjust letter boldness, size and the gray they print
  in, so your markers cover them completely.
- **Picture tuning**: mix colors in fades, color boost (brings out shapes in
  dark areas) and shape smoothing.
- **Printable pages** (Letter or A4, 300 DPI) with a color key along the top
  whose circles you fill in with your own markers.
- **Finished look**: save a full-color answer key page too.
- Wide pictures are turned to fit an upright page automatically.

## Download

Get the latest version from the
[Releases page](https://github.com/redbeard1083/dotflow-maker/releases).

| System | File | How to start it |
| --- | --- | --- |
| Linux (any) | `Dotflow-Maker-x86_64.AppImage` | Make it executable (`chmod +x`), then double-click. On first start it adds itself to your app launcher. |
| Linux (Flatpak) | `Dotflow-Maker.flatpak` | `flatpak install --user Dotflow-Maker.flatpak` |
| Windows 10/11 | `Dotflow-Maker-windows-x86_64.zip` | Unzip and run `Dotflow Maker.exe`. If SmartScreen warns, choose **More info → Run anyway**. |
| macOS 11+ | `Dotflow-Maker-macos.dmg` | Drag the app to Applications. The first time, right-click it and choose **Open**. |

The Windows and macOS builds aren't signed with a paid developer certificate
yet, which is why those systems ask for confirmation the first time.

## How to use

1. **Open a picture** (or drop one onto the window).
2. Pick how many **colors** and **letters across** you want, and check the
   preview with *Letters + color hint* or *Finished look*.
3. Adjust the letter **boldness**, **size** and **letter gray when printed**
   to suit your markers.
4. **Save letter sheet to print**, and optionally **Save finished look** as an
   answer key.

## Building from source

You need [Rust](https://rustup.rs) (stable).

```sh
cargo run --release
```

Packages:

- AppImage: `./build-appimage.sh` (writes `dist/Dotflow-Maker-x86_64.AppImage`)
- Flatpak: `flatpak-builder --user --install --force-clean build-dir packaging/flatpak/io.github.redbeard1083.DotflowMaker.yml`
- Windows and macOS are built by GitHub Actions (see `.github/workflows/release.yml`).

To publish a release, push a version tag such as `v0.1.0`. GitHub Actions
builds all four packages and attaches them to the release.

## License

[MIT](LICENSE). The bundled DejaVu Sans Bold font is under its own free
license ([packaging/DejaVu-LICENSE.txt](packaging/DejaVu-LICENSE.txt)).
