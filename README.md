# Gridfinity Generator

A desktop app for generating [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It runs on Linux and Windows, with an untested version for macOS, and saves STL and 3MF files ready for 3D printing, or sends them straight to your slicer.

It makes three kinds of part, at a size you choose, with a 3D preview and roughly how much filament they need:

- **Hollow bins**, with optional stacking lips, label tabs, scoops and magnet holes.
- **Shadow boxes**: solid bins with a pocket for each of your tools, traced from photos of them on white A4 or Letter paper. Choose a photo, or drop it on the window. Pockets have finger scoops, and the bins can have stacking lips and magnet holes.
- **Baseplates**, with optional magnet and screw holes, and edging to fit a drawer.

Parts that are too large for the bed of your printer can be split into pieces that fit. Pieces of bins and shadow boxes have to be glued together.

Every change to the part can be undone, and a part can be saved as a project to change it later, such as after a test print. Press F1 in the app for help, including how to take a good photo. Every value that the app starts with can be changed under **Settings**.

The app works offline. If you agree, it asks GitHub for the latest version each time it opens, and shows a link if there is a newer one. GitHub then sees your IP address, but the app sends nothing else about you.

**Status:** all of the above works. The Linux and Windows versions have been tested, but not the macOS one. Shadow boxes have not been tested much with real photos, so print a small one first.

See [SPECS.md](SPECS.md) for the design, dimensions and supported platforms.

## Download

Get the file for your system from the [latest release](https://github.com/TimMurphy/gridfinity-generator/releases/latest), unpack it and run the program in it. The macOS version is built automatically, and nobody has used it yet.

## Development

The desktop app is in [crates/desktop](crates/desktop) and the geometry library is in [crates/gridfinity](crates/gridfinity). You need a stable [Rust](https://rustup.rs/) toolchain and a C compiler.

Run the app:

```sh
cargo run --release
```

Run the tests:

```sh
cargo test
```

Without the app, write a hollow 1x1 bin, three units high with a stacking lip, to `bin-1x1x3.stl` in the current directory:

```sh
cargo run --example export_bin
```

### Release a new version

1. Change `version` in [Cargo.toml](Cargo.toml), run `cargo check` to update `Cargo.lock`, and merge that into `main`.
2. On GitHub, go to **Actions > Release > Run workflow**, and type the same version.

This builds the app for Linux, Windows and macOS, and publishes the files with the notes in [release-notes.md](.github/release-notes.md) and a list of the merged pull requests.

## Licence

[MIT](LICENSE)
