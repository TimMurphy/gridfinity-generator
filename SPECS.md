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

## Desktop app

- Built with [egui](https://github.com/emilk/egui), which is written in Rust and supports every platform above. It draws with OpenGL.
- Opens maximised, keeping the title bar and close button.
- Uses one high contrast theme, whatever the system theme is: white on black, with yellow for the control that is hovered or focused, and a yellow outline round a box being typed in. Text has a contrast of at least 7:1 (WCAG AAA) and other parts of controls at least 3:1. Disabled controls are dimmed.
- Makes hollow bins. It asks for length × width × height in units, using number boxes, and starts at 1 × 1 × 3.
- Length and width go from 1 to 23 units, and height from 2 to 142. The upper limits are the most whole units that fit in 1,000 mm (965.5 mm and 994 mm). They are the app's limits, not the library's.
- Shows the outside size of the bin.
- Saves STL or 3MF, with a button for each, through the system's save dialog. It suggests a name such as `bin-1x1x3.stl`.
- Adds `.stl` or `.3mf` to any name that does not end in the one being saved. If that file already exists, it shows an error instead of replacing it.
- Replacing a file is all or nothing: if saving fails, the old file is left as it was. Read-only files are not replaced.
- Closing the app waits for a file that is being written.
- Keeps responding while the save dialog is open, and shows where the file was saved or what went wrong, including when no save dialog is available.

### 3D preview

- Fills the window below the controls.
- Shows the same mesh that is saved, so what you see is what you print.
- Updates as soon as the length, width or height changes.
- Starts with the whole bin in view, seen from above and to one side, so that the inside is visible.
- Drag to rotate, and scroll or pinch to zoom. A **Reset view** button goes back to the starting view.
- Changing the size fits the new bin in view and keeps the angle.
- Follows the high contrast theme: a light bin on the black background, with each face shaded by its direction. Every visible face has a contrast of at least 3:1 with the background.
- Bins are built in the background, and the last one stays on show until the next is ready. The app keeps responding with the largest bin, 23 × 23 × 142 units, which has about 290,000 triangles.
- Edges are smoothed where the graphics driver supports it.
- Zooming in works like a camera lens, so it never cuts the bin open.
- Drawn with OpenGL through egui, without adding a 3D engine. If it cannot be drawn, an error is shown in its place and saving still works.
- Viewing only: it does not change the bin or the saved file.

## Dimensions

All sizes are in millimetres, with Z pointing up. Parts are centred on the Z axis and stand on `z = 0`.

- **Grid pitch:** 42 mm.
- **Clearance:** 0.5 mm, so a 1x1 part is 41.5 mm wide and deep, and each extra grid square adds 42 mm.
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

A bin with an open top and no stacking lip. Length runs along X and width along Y. There is a foot under every grid square, and the feet join at the top, 4.75 mm up. The rest of the first height unit is solid, with walls above it. There are no dividers, so the inside is one open space. The wall thickness and floor height are our own choices, not figures from the Gridfinity specification.

| Part of the bin         | Size                    |
| ----------------------- | ----------------------- |
| Outside length or width | 42 mm × units - 0.5 mm  |
| Inside length or width  | 42 mm × units - 2.9 mm  |
| Wall thickness          | 1.2 mm                  |
| Inside floor            | 7 mm above the base     |
| Height                  | 2 units (14 mm) or more |

## Export

- STL files are binary, in millimetres.
- 3MF files hold one object, in millimetres, with its corner at the origin. They are compressed, and slicers do not have to guess the units as they do with STL.
- OrcaSlicer 2.5.4 reads a 3 × 2 × 3 bin in both formats as one closed part of the right size.

## Quality

- Every shape must be watertight, with normals facing outwards and the right overall size and volume. Tests check this on the exported STL, as a slicer would read it.
- Changes reach `main` through pull requests only.
- CI must pass before merging: formatting, lint with warnings as errors, compile and all tests.

## Roadmap

### First milestone

- [x] Export one solid 1x1 foot as STL
- [x] Test that the mesh is watertight, its normals face outwards and its overall size is right

### Next

- [x] Linux desktop app: choose a size and save as STL
- [x] 3D preview in the desktop app
- [x] 3MF export
- [x] Hollow 1x1 bins
- [x] Bins larger than 1x1
- [ ] Baseplates

### Later

- [ ] Send to slicer
- [ ] Stacking lip
- [ ] Dividers
- [ ] Label tabs
- [ ] Scoops
- [ ] Magnet holes
- [ ] Screws
- [ ] Shadow boxes with photos
