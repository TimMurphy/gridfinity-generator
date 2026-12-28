# Gridfinity Generator

A desktop app for generating [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It will run on Linux first and create STL and 3MF files ready for 3D printing.

**Status:** early days. The Linux desktop app can turn photos of your tools into shadow boxes, which are solid bins with a pocket for each item. It can also save hollow bins, with optional stacking lips, label tabs and scoops, and baseplates as STL or 3MF, both with optional magnet holes, and baseplates with optional screw holes, at a size you choose, with a 3D preview. It can send them straight to your slicer.

See [SPECS.md](SPECS.md) for the design, dimensions, supported platforms and roadmap.

## Development

The desktop app is in [crates/desktop](crates/desktop) and the geometry library is in [crates/gridfinity](crates/gridfinity). You need a stable [Rust](https://rustup.rs/) toolchain.

Run the app:

```sh
cargo run
```

Run the tests:

```sh
cargo test
```

Without the app, write a hollow 1x1 bin, three units high with a stacking lip, to `bin-1x1x3.stl` in the current directory:

```sh
cargo run --example export_bin
```

## Licence

[MIT](LICENSE)
