# Gridfinity Generator

A desktop app for generating [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It will run on Linux first and create STL and 3MF files ready for 3D printing.

**Status:** just started. There is no working code yet, so everything below describes the plan.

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

- [ ] Export one solid 1x1 foot as STL
- [ ] Test that the mesh is watertight, its normals face outwards and its overall size is right

### Next

- [ ] Linux desktop app
- [ ] 3MF export
- [ ] Hollow bins
- [ ] Baseplates

### Later

- [ ] Stacking lip
- [ ] Dividers
- [ ] Label tabs
- [ ] Scoops
- [ ] Magnet holes

## Licence

[MIT](LICENSE)
