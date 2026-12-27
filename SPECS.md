# Specifications

What Gridfinity Generator does, and the decisions behind it. See the [README](README.md) for an introduction and how to build it.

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

## Dimensions

All sizes are in millimetres, with Z pointing up. Parts are centred on the Z axis and stand on `z = 0`.

- **Grid pitch:** 42 mm.
- **Clearance:** 0.5 mm, so a 1x1 part is 41.5 mm wide and deep.
- **Outside corner radius:** 3.75 mm.
- **Height unit:** 7 mm, including the foot.

The foot dimensions match community sources. They have not been checked against the official specification or with a test print.

### Foot

A solid 1x1 foot. It is 35.6 mm wide at the bottom and 41.5 mm at the top.

| Part of the foot, bottom to top | Height                          |
| ------------------------------- | ------------------------------- |
| 45 degree chamfer               | 0.8 mm                          |
| Straight wall                   | 1.8 mm                          |
| 45 degree chamfer               | 2.15 mm                         |
| Total                           | 4.75 mm                         |

### Hollow bin

A 1x1 bin with an open top and no stacking lip. The first height unit is solid, with walls above it. The wall thickness and floor height are our own choices, not figures from the Gridfinity specification.

| Part of the bin         | Size                    |
| ----------------------- | ----------------------- |
| Outside width and depth | 41.5 mm                 |
| Inside width and depth  | 39.1 mm                 |
| Wall thickness          | 1.2 mm                  |
| Inside floor            | 7 mm above the base     |
| Height                  | 2 units (14 mm) or more |

## Export

- STL files are binary, in millimetres.
- 3MF is planned.

## Quality

- Every shape must be watertight, with normals facing outwards and the right overall size and volume. Tests check this on the exported STL, as a slicer would read it.
- Changes reach `main` through pull requests only.
- CI must pass before merging: formatting, lint with warnings as errors, compile and all tests.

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
