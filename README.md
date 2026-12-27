# Gridfinity Generator

A desktop app for generating [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It will run on Linux first and create STL and 3MF files ready for 3D printing.

**Status:** early days. The library can export a solid 1x1 foot or a hollow 1x1 bin as STL. There is no desktop app yet.

See [SPECS.md](SPECS.md) for the design, dimensions, supported platforms and roadmap.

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
