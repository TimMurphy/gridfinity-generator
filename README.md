# Gridfinity Generator

A desktop app for generating [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It runs on Linux and saves STL and 3MF files ready for 3D printing, or sends them straight to your slicer.

It makes three kinds of part, at a size you choose and with a 3D preview:

- **Hollow bins**, with optional stacking lips, label tabs, scoops and magnet holes.
- **Shadow boxes**: solid bins with a pocket for each of your tools, traced from photos of them on white A4 or Letter paper. Pockets have finger scoops, and the bins can have stacking lips and magnet holes.
- **Baseplates**, with optional magnet and screw holes.

Press F1 in the app for help, including how to take a good photo. Every value that the app starts with can be changed under **Settings**.

**Status:** all of the above works. There are no packages to install yet, so you have to build it yourself. Shadow boxes have not been tested much with real photos, so print a small one first.

See [SPECS.md](SPECS.md) for the design, dimensions and supported platforms.

## Development

The desktop app is in [crates/desktop](crates/desktop) and the geometry library is in [crates/gridfinity](crates/gridfinity). You need a stable [Rust](https://rustup.rs/) toolchain.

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

## Licence

[MIT](LICENSE)
