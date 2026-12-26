# Gridfinity Generator

A generator for [Gridfinity](https://gridfinity.xyz/) storage parts, written in Rust. It will produce STL files ready for 3D printing.

**Status:** just started. There is no working code yet, so everything below describes the plan.

## Approach

- **Direct mesh generation.** Meshes are built directly, without a CAD library. Shapes are modelled as rounded rectangles at different heights, joined together.
- **Library first.** The geometry lives in a library crate with a thin command-line program on top, so a browser version can come later.

## Roadmap

### First milestone

- [ ] Export one solid 1x1 foot as STL
- [ ] Test that the mesh is watertight, its normals face outwards and its overall size is right

### Next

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
