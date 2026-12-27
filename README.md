# Gridfinity Generator

A desktop app for generating [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It will run on Linux first and create STL and 3MF files ready for 3D printing.

**Status:** early days. The library can export a solid 1x1 foot or a hollow 1x1 bin as STL. There is no desktop app yet.

## Approach

- **Direct mesh generation.** Meshes are built directly, without a CAD library. Shapes are modelled as rounded rectangles at different heights, joined together.
- **Library first.** The geometry lives in a library crate, separate from the desktop app, so other versions can share it.

## Platforms

| Platform                  | Plan                      |
| ------------------------- | ------------------------- |
| Linux                     | First version             |
| Windows and macOS         | Likely later              |
| WebAssembly (browser)     | Possible, but less likely |

There will not be a command-line version.

## Roadmap

### First milestone

- [x] Export one solid 1x1 foot as STL
- [x] Test that the mesh is watertight, its normals face outwards and its overall size is right

### Next

- [ ] Linux desktop app
- [ ] 3MF export
- [x] Hollow 1x1 bins
- [ ] Bins larger than 1x1
- [ ] Baseplates

### Later

- [ ] Stacking lip
- [ ] Dividers
- [ ] Label tabs
- [ ] Scoops
- [ ] Magnet holes

## Development

The library is in [crates/gridfinity](crates/gridfinity). You need a stable [Rust](https://rustup.rs/) toolchain.

Run the tests:

```sh
cargo test
```

Write a hollow 1x1 bin, three units (21 mm) high, to `bin-1x1x3.stl` in the current directory:

```sh
cargo run --example export_bin
```

## Licence

[MIT](LICENSE)
