# Specifications

What Gridfinity Generator does, and the decisions behind it. See the [README](README.md) for an introduction and how to build it.

## Approach

- **Direct mesh generation.** Meshes are built directly, without a CAD library. Shapes are modelled as rounded rectangles at different heights, joined together.
- **Library first.** The geometry lives in a library crate, separate from the desktop app, so other versions can share it.

## Platforms

| Platform              | Plan                      |
| --------------------- | ------------------------- |
| Linux and Windows     | Released and tested       |
| macOS                 | Released but not tested   |
| WebAssembly (browser) | Possible, but less likely |

There will not be a command-line version.

## Desktop app

- Built with [egui](https://github.com/emilk/egui), which is written in Rust and supports every platform above. It draws with [wgpu](https://wgpu.rs/), which uses DirectX 12 on Windows, Metal on macOS, and Vulkan or OpenGL on Linux.
- Works without a graphics card, as in a virtual machine. Windows then draws with its own software for DirectX 12. OpenGL is not used there, because Windows only has version 1.1 of it without a graphics driver.
- If the app cannot start, crashes or loses the graphics driver, it closes and a message says why. Windows has no terminal to show it in.
- Opens maximised, keeping the title bar and close button, unless the settings say otherwise.
- In a window at least 656 points wide, maximised or not, the controls are in the same sidebar on the left, in cards with two controls in each row, and with the buttons for saving and sending right under them. The size of the part is above the preview, which fills the rest. In a window less than 908 points wide, the longest size has no space beside **Reset view**, **Settings** and **Help**, so any size is on a line below them. A window less than 656 points wide has the controls in lines above the preview. The smallest window is 480 × 400 points. Messages about the size, such as that text was made smaller to fit, are below the buttons, so that they do not move when one appears. Other messages are above the preview.
- Controls that do not fit scroll, but the kinds of part and the buttons stay in place, and so does the colour in a small window. The settings and the help scroll in the same way, under their tabs. No control has to scroll in a window of at least 916 × 656 points, or in one that is too narrow for the sidebar and at least 508 points high, and the preview keeps at least 130 points of height in the smallest one, less any messages.
- Whatever scrolls has a visible scroll bar that can be dragged, as laptops have no scroll wheel. It goes away when everything fits. Moving to a control with Tab or Shift+Tab scrolls to it.
- **Send to slicer** is the main button, so it is yellow. Yellow buttons have a white outline when hovered or focused.
- Uses one high contrast theme, whatever the system theme is: near-white text on dark blue-grey, with rounded controls. Yellow is for what is chosen or switched on, the text and outline of the control that is hovered or focused, and the outline of a box being typed in. Text has a contrast of at least 7:1 (WCAG AAA) and other parts of controls at least 3:1. Disabled controls are dimmed.
- Makes hollow bins, [shadow boxes](#shadow-box) and baseplates, chosen with a row of buttons. It asks for length × width × height in units, using number boxes, and starts with a 1 × 1 × 3 bin.
- Each of these boxes is between a **−** and a **+** button, which change the size by one unit. A button is disabled at the smallest or largest size. Screen readers get names such as "Increase length". The boxes in the settings do not have these buttons.
- Bins have a **Stacking lip** switch, which starts on, and **Label tab** and **Scoop** switches, which do not.
- Switching **Scoop** on shows a box for its radius, which starts at 10 mm. The most allowed depends on the height of the bin, and a lower bin makes a larger scoop smaller until the bin is made higher again.
- Shadow boxes have the same size boxes and magnet holes as hollow bins, but no label tab or scoop. They have a **Stacking lip** switch of their own, which starts off.
- Bins and baseplates have a **Magnet holes** switch, which starts off. Switching it on shows boxes for the diameter and thickness of the magnet, starting at 6 mm and 2 mm. Bins and baseplates share these settings, so that their magnets meet.
- Baseplates also have a **Screw holes** switch, which starts off. Switching it on shows boxes for the diameters of the screw and its head, starting at 3 mm and 6 mm. A wide screw makes a small head wider until the screw is made narrower again.
- Baseplates have a **Fit to drawer** switch as well. See [Fit to drawer](#fit-to-drawer).
- Every kind of part has a **Split for print bed** switch of its own. See [Split for print bed](#split-for-print-bed).
- The part has a colour, which starts white, and text on a label has its own, which starts black. Both can be changed. They are used in the preview and in 3MF files.
- A colour is chosen from a list of 12 that filament often comes in, each with its name and a square of the colour: white, grey, black, brown, red, orange, yellow, green, light blue, blue, purple and pink. A box at the bottom of the list takes a code such as `#FF8000` for any other colour, with or without the `#`. The colour changes as soon as the code is complete. The closed list shows the name, or the code if the colour is not in the list.
- Baseplates have no height box, as only the holes for magnets and screws change their height. Switching between a bin and a baseplate keeps the length and width.
- Length and width go from 1 to 23 units, and height from 2 to 142. The upper limits are the most whole units that fit in 1,000 mm (a 965.5 mm bin or a 966 mm baseplate, and 994 mm high, or 997.55 mm with a stacking lip). A bottom aligned label tab with the highest raised text brings that to 999.95 mm. They are the app's limits, not the library's. Edging for a drawer can bring a baseplate of 23 units to just under 1,008 mm.
- Shows the outside size of the part, to the nearest 0.01 mm, in smaller text if there is little space beside it. The height includes the stacking lip, and any label tab or raised text above it.
- Shows about how much filament the part needs beside its size, such as "about 23 g". See [Filament needed](#filament-needed).
- Saves STL or 3MF, with a button for each, through the system's save dialog. It suggests a name such as `bin-1x1x3.stl` or `baseplate-3x2.3mf`. Bins without a stacking lip have `-no-lip` after the size, and then bins with a scoop have `-scoop`. Parts with magnet holes have `-magnets` after that, and then baseplates with screw holes have `-screws`. Baseplates with edging have their outside size right after the units, such as `baseplate-4x3-199x149mm.stl`. Shadow boxes have names such as `shadow-box-3x2x3-no-lip.stl`. Bins with a label tab have the text after that, such as `bin-1x1x3-M3-bolts.stl`, or `-tab` if there is none. Parts that are cut end in the number of pieces, such as `baseplate-6x4-2-pieces.3mf`.
- Adds `.stl` or `.3mf` to any name that does not end in the one being saved. If that file already exists, it shows an error instead of replacing it.
- Replacing a file is all or nothing: if saving fails, the old file is left as it was. Read-only files are not replaced.
- Closing the app waits for a file that is being written or sent. It asks first if there are [changes that are not saved](#changes-that-are-not-saved).
- Ctrl+S, or Command+S on a Mac, does the same as **Save STL**. It does nothing while that button is disabled, or while the help or the settings cover it.
- Keeps responding while the save dialog is open, and shows where the file was saved or what went wrong, including when no save dialog is available. The message that a part was saved or sent goes away when the part changes, also by undoing. If it was changed before the save finished, the message says so. Errors stay until the next save.

### Label controls

- Hidden until **Label tab** is on: side, position, text, font, bold, italic, underline, size, raised or engraved, text height or depth, and text colour.
- Position is recessed, top aligned or bottom aligned, starting at recessed. With a stacking lip, the app says that bins cannot stack on the other two.
- If the text is empty, the tab is plain.
- The font starts as the system's sans-serif font, as given by `fc-match`. The list has every installed font family and a search box. It is read when first needed. If no fonts are found, the app uses one of its own.
- Bold uses the family's bold font, or the weight setting of a variable font. Without bold, variable fonts are set to a regular weight. If a font has neither, the app says so and leaves the text out. Italic slants the letters if the family has no italic font, or only has one of the wrong weight.
- Size is the height of capital letters, from 1 to 12 mm, starting at 5 mm. Text that does not fit is made smaller, and the app shows the size used.
- Raised text has a height and engraved text a depth, starting at 0.6 mm. The most allowed depends on the position, the style and the stacking lip. A larger choice is kept, and comes back when they allow it again.
- Characters that the font does not have are left out, and the app lists them.
- Hebrew and Arabic read from right to left, with any numbers and Latin letters among them from left to right. Text can mix scripts, and each is shaped by its own rules.

### Shadow box controls

- **Add items from photo…** opens a photo of items lying on a sheet of white A4 or Letter paper. All four edges of the paper have to be visible, as they give the scale and the angle that the photo was taken from. This can be repeated, and each photo adds its items to the box.
- A photo can also be dropped on the window, whichever part is showing. While it is over the window, a message over everything says that it can be dropped. Once a photo has been read, dropped or not, the app changes to the shadow box and shows it.
  - Only one photo can be dropped at a time. None can be dropped while another photo is being opened or checked, as that would lose what was done with it, or while the help, the settings or the question about new versions covers the window. The message over the window says so, and stays above the preview after dropping.
  - A file that is not a photo, or a folder, gives the same error as in the file dialog. The app does not change to the shadow box then.
  - An error about a photo stays until the next photo is opened, the one being checked is closed, or another kind of part is chosen.
  - This works on Windows, macOS and Linux with X11. It does nothing on Linux with Wayland, as winit, the library that egui uses for windows, does not support dropping files there yet. The file dialog works on all of them. Dropping has only been tested with X11.
- Photos can be JPEG, PNG or WebP. They are turned the right way up, and made smaller if they are over 2,048 pixels on the longer side. HEIC, which iPhones use by default, is not supported: convert those photos first, or set the camera to "Most Compatible".
- The photo is shown with a line round every item found. Once the paper is found, the photo is aligned: only the paper is shown, straight and as if seen from right above.
  - If the paper was not found, the whole photo is shown instead, with circles to drag to the corners of the paper. Items can be added once all four have been moved.
  - **Sensitivity** finds paler items when it is higher, and leaves out more of the shadows when it is lower. It starts at 50%. Items that were left out by hand stay left out when this or the paper changes, even if they were not found for a while.
  - Clicking an item leaves it out, or puts it back.
  - An item that reaches the edge of the paper is pointed out, as part of it may be missing.
- **Add items** puts the chosen items where there is space, and makes the box longer or wider if there is not enough. It never makes the box smaller.
- A plan of the box, seen from above with the front at the bottom, is next to the 3D preview, or above it in a tall window. Drag an item to move it, and drag the circle on the selected item to turn it. It stops at right angles easily.
- Items can also be selected with the keyboard: press Tab until the plan has a border, then use the arrow keys to go through them.
- The selected item has boxes for its length, pocket depth, angle and finger scoop, and buttons to duplicate and delete it. The Delete and Backspace keys delete it too, unless a box is being typed in. Pockets start 10 mm deep, or as deep as the box allows. New items have a finger scoop straight across the middle, which can be switched off.
- A finger scoop has boxes for its place along and across the item, its length, its width and its angle. In the plan, drag the part of the scoop beside the item to move it, and drag the circle on the scoop to turn it. Drag the square on its end or side to make it longer or wider, which changes both ends or both sides.
- A finger scoop goes with its item when that is moved or turned, but keeps its own direction in the box.
- Pointing at a circle or square says what it does.
- Changing the length makes the whole shape larger or smaller. This corrects thick items, whose tops are nearer to the camera and so look larger than they are.
- An item that does not fit in the box is shown in red with a warning. The part outside is left out.
- **Delete all items** empties the box. [Undo](#undo-and-redo) puts back what was deleted, whether that was one item or all of them.
- Items are kept in a [project](#projects), and are gone when the app closes without saving one.

### Undo and redo

- **Undo** and **Redo** buttons go through the changes to the part. They are beside the kinds of part in the sidebar, and after **Reset view** in a small window. A button is disabled when there is nothing to undo or redo.
- The keys are Ctrl+Z to undo, and Ctrl+Shift+Z or Ctrl+Y to redo. On a Mac they use Command instead of Ctrl. Holding them down repeats them.
- Every change to the part counts: its kind, size, options, label and colours, and everything about the items in a shadow box. Switching the kind of part is a change of its own, so what is undone is always on show.
- Settings, the view and which item is selected do not count. **Use now** in the settings does change the part, as one change.
- A whole drag is one change, in the plan or on a number box. So is all typing in one box until it is left or something is undone, and adding the items from a photo, even if that made the box larger. Whatever ends up as it was before is not a change.
- Values that the app adjusts by itself, such as a scoop held back by a low bin, are not changes. Neither is going through the boxes with Tab, as a box only changes a number if what it shows is different.
- A new change clears what could be redone. The last 200 changes are kept until the app closes or a project is opened. They share the outlines of items, so they take little memory.
- Undoing a change to an item selects it. Undoing its deletion selects it again as well.
- While typing in a box, the keys undo changes to the part instead of single letters. If a number box is empty, or what is in it did not change the part, undo first puts its number back. Boxes in the settings, and in lists such as the fonts, keep the undo of their own text.
- The keys do nothing during a drag, or while a list, the help, the settings or the question about new versions is open. Undo and redo are off while a photo is being checked, as it covers the items. They work again once it is added or cancelled.

### Projects

A project is a file with everything about a part, to change it later, such as after a test print.

- A **Project** button opens a list with **Open project…** (Ctrl+O), **Save project** (Ctrl+Shift+S) and **Save project as…**. On a Mac, the keys use Command instead of Ctrl. Ctrl+S still saves an STL file. The button is beside the buttons for saving in the sidebar, and beside **Settings** in a small window. The keys do nothing while something covers the window.
- **Save project** asks for a name the first time. After that, or after opening a project, it replaces that file without asking, and pointing at it shows which file that is. **Save project as…** always asks. It suggests the same names as for STL files, with the extension `.gridfinity`. As with other files, saving is all or nothing.
- Everything that [undo](#undo-and-redo) covers is in the file, including the options of the other kinds of part, and the items with their outlines and finger scoops. Settings, the size of the print bed, the view, photos and the changes that can be undone are not.
- Opening a project replaces the part and starts a new list of changes to undo. If anything is wrong with the file, the part in the window stays as it is and a message says what is wrong.
- A project cannot be opened while a photo is being checked, as its items would end up in the wrong part. No photo can be added while a project is being opened or saved.
- Dropping a project on the window does not open it.

#### Changes that are not saved

- Closing the app, or opening another project, asks first if the part has changed since the project was saved or opened, or since the app started. The answers are to save the project, to go on without saving, or to cancel.
- A change that was undone does not count. Neither does saving an STL or 3MF file as saving the project.
- If saving fails or is cancelled, the app stays open and the part stays.
- Closing the app also asks if a photo is being checked, as that is not in the project.
- This works for the button of the window and for Ctrl+Q, also while the window is minimised. On a Mac it works for **Quit** in the menu and Command+Q, but not for quitting from the Dock or logging out. This has not been tested on a Mac.
- It does not ask if the graphics driver has stopped, as the window can then no longer show the question.

#### Project files

- A text file in the style of the [settings](#settings), with a line such as `length = 1` for each value, a section `[item]` for each item, and `[end]` as the last line. Text is in quotation marks. Lines that start with `#` are comments. No library is needed for this, and people can read it.
- Numbers are written with as many decimals as they need, so opening and saving again changes nothing at all.
- The first value is the format, which is 2. Format 2 added cutting bins and shadow boxes, which are whole in files of format 1. The number goes up whenever a value is added or changes its meaning. Newer versions of the app open files of all older formats. A value that an older format does not have gets a fixed value, which is how all parts were then, and never the user's settings. A file of a newer format is refused with a message to update the app.
- Files can come from anyone, so nothing in them is trusted. A file is refused if a value is missing, unknown, twice in it or outside what the app allows. Values are not adjusted, unlike in the settings, as the part would be another one without anyone noticing.
- The most in a file is 4 MB, 500 items, 20,000 points in all outlines together, and about 100,000 places where outlines cross. Items are 1 to 2,000 mm long. These are far more than in real boxes, and keep the app responding. A part with more than that is not saved either, and a message says why.

### Filament needed

- The weight is an estimate from the mesh, as only a slicer knows exactly. Everything less than 1 mm below a surface counts as solid, which is about two lines along the sides and four or five layers at the top and bottom. The infill percentage applies to the rest.
- Walls under 2 mm thick, such as those of bins, are solid, and plastic near two surfaces is only counted once. The estimate is never more than the weight of the solid part.
- The infill starts at 15% and can be 0 to 100%. The density starts at 1.24 g/cm³, for PLA, and can be 0.3 to 10 g/cm³. Both are settings. They only change this figure, not the files or the slicer.
- It is in whole grams, or in tenths of a kilogram from 1,000 g. Text on a label is included, at the same density.
- It is worked out in the background after the preview is ready, which takes about half a second for the largest parts. Until then it says "about … g", never the weight of the part before.
- The solid part is measured at 40,000 points under the surface, which are always the same ones, so a part always gets the same figure.
- PrusaSlicer 2.7.2 was used to check it, with 0.45 mm lines, 0.2 mm layers, two lines along the sides, five layers at the top and four at the bottom. At 15% infill, the estimates for five hollow bins and two shadow boxes are within 3%, and those for four baseplates are 5 to 11% low, probably because slicers also print narrow strips solid. A 1 × 1 × 3 bin is 10.7 g, and 10.9 g in PrusaSlicer. Labels with text, parts over 4 units long and other slicers have not been compared.
- Not included: supports, brims, purging between colours, and slicer settings with more or fewer solid lines or layers.

### Fit to drawer

Makes a baseplate for the inside length and width of a drawer, in millimetres.

- As many whole units are used as fit. The rest is filled with [edging](#edging), so that the baseplate does not slide. The boxes for the length and width in units show the result, and cannot be changed meanwhile. The units that were chosen come back when this is switched off.
- **Space to leave** is how much smaller the baseplate is than the drawer, in total in each direction, so that it goes in easily. It starts at 1 mm, and can be 0 to 20 mm.
- **Length edging** is on both sides, or only on the left or right. **Width edging** is on both sides, or only at the front or back. Both start on both sides, which get the same width.
- The length and width of the drawer start at 200 and 150 mm, and can be 10 to 2,000 mm. Typed sizes count to the nearest 0.01 mm.
- If not even one unit fits in a direction, a message says how large the drawer has to be, and the baseplate cannot be saved or sent. The preview then shows one unit in that direction.
- If more than 23 units would fit in a direction, the baseplate is 23 units long or wide, without edging in that direction, and a message says that it does not fill the drawer.

### Split for print bed

Cuts a part that is larger than the printer's bed into pieces that fit on it. This works for hollow bins, shadow boxes and baseplates.

- Each kind of part has its own switch, which starts off. The size of the bed is in the settings only, as it goes with the printer and not with the part. It counts straight away, and starts at 220 × 220 mm. Length and width can each be 42 to 2,000 mm, and are the area that can be printed on, less any brim. The height of the printer does not count.
- Cuts are only between grid squares, straight across the whole part, so the pieces are in rows and columns.
- There are as few pieces as possible, with sizes as even as whole units allow. A row of 6 units on a bed for 5 becomes 3 and 3, not 5 and 1.
- [Edging](#edging) stays on the outside of the baseplate and counts towards the size of its pieces, so those can have fewer units than the rest.
- Bins are 0.25 mm smaller than their grid squares on each outer side, and that counts as well: a bin of 5 units fits on a bed of 209.5 mm, and a baseplate needs 210 mm.
- If that needs fewer pieces, all of them are turned by a quarter in the file. The preview never turns them.
- A part that fits is not changed at all, even if it has to be turned to fit.
- If not even one unit with its edging fits on the bed, a message says how large the bed has to be, and the baseplate cannot be saved or sent. The preview then shows it whole. Every bed that can be chosen has space for one unit of a bin.
- The number of pieces is below the buttons. The size above the preview is that of all pieces together, without gaps, and so is the weight.
- The preview shows the pieces where they belong, with 10 mm between them. The plan of a shadow box shows it whole.
- All pieces are in one file, in both formats, so that one name is enough and saving stays all or nothing. In 3MF, which is better for this, each is an object with a name such as `Baseplate, row 1, column 2`. Slicers can arrange those on several plates. In STL they are apart in one mesh, which most slicers can split into objects. Rows count from the front, and columns from the left.
- See [Pieces of a baseplate](#pieces-of-a-baseplate) and [Pieces of a bin](#pieces-of-a-bin) for their shape.

### Send to slicer

- A **Send to slicer** button opens the part in the slicer registered on the system, without a save dialog. That is the default app for 3MF files, whichever slicer it is. The app has no list of slicers and no setting of its own.
- To use another slicer, change the system's default app for 3MF files.
- If no app is registered for 3MF files, it says so. It does not fall back to an archive manager, which could open them because they are also ZIP files.
- Always sends 3MF, as its units are certain.
- On Linux it looks up and starts the slicer with `gio`, which is part of GLib. On macOS it uses the `open` command, and on Windows it does the same as double-clicking the file. The slicer keeps running when the app closes.
- If no app is registered, Windows may ask which one to use instead.
- The slicer decides whether to open a new window or use one that is already open.
- Sent files go in `gridfinity-generator/sent` in the system's cache folder: `~/.cache` on Linux, which Flatpak slicers can read, `~/Library/Caches` on macOS and `%LOCALAPPDATA%` on Windows. Each one gets its own folder, so sending a part again never replaces a file that was changed in the slicer. Files older than a week are deleted at the next send, unless they have been changed.
- Waits at most 5 seconds for the system each time, so that it cannot stop the app from closing. After that, Linux gives an error. Windows and macOS may still be starting a large slicer, so there it counts as sent.
- Slicers installed as Snaps probably cannot read the sent file, as Snaps have no access to hidden folders such as `~/.cache`. Save the part and open it there instead. This has not been tested.

### Settings

- A **Settings** button beside **Help**, or Ctrl+comma, opens the settings over the rest of the window. Every value that the app starts with has a setting. Limits, such as the largest bin, do not.
- There are six pages:

| Page         | Settings                                                                                                                                                          |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| General      | Kind of part, length, width, height, colour, starting view of the preview, opening maximised or else the size of the window, checking for new versions            |
| Printer      | Filament density, infill, the size of the bed                                                                                                                     |
| Bins         | Stacking lip, label tab, scoop and its radius, split for print bed, magnet holes and the size of the magnet, which baseplates and shadow boxes share              |
| Baseplates   | Fit to drawer, the size of the drawer, space to leave, sides with edging, screw holes and the size of the screw, split for print bed                              |
| Labels       | Side, position, text, font, bold, italic, underline, raised or engraved, size, height or depth, colour                                                            |
| Shadow boxes | Stacking lip, split for print bed, clearance, pocket depth, space between new items, finger scoop with its width and how far it goes past the item, photo choices |

- Changing a setting does not change the part in the window. The app starts with the new values the next time it opens. New items in a shadow box, the next photo and **Reset view** use them once the settings are closed.
- The filament density, the infill and the size of the print bed have no controls in the window. They change the weight beside the size, and where a part is cut, straight away, even while the settings are open.
- **Use now** also changes the controls in the window to the settings. Items in a shadow box stay as they are, and a photo that is open changes too.
- **Copy from window** changes the settings to what the controls in the window are.
- **Restore original** changes every setting on all pages back to what it is in a new installation. It leaves out whether to [check for new versions](#new-versions), as that is an answer from the user and not a starting value.
- Settings are saved when they are closed, or when the app closes. If that fails, the app says so.
- They are in `gridfinity-generator/settings.txt` in `$XDG_CONFIG_HOME`, or `~/.config` if that is not set: a text file with a line such as `length = 1` for each setting. Values that make no sense are replaced by the original ones, and the app names them. Closing the settings repairs the file. Numbers outside the limits are moved to the nearest one allowed.
- The font is kept by name. If it is not installed, the system's sans-serif font is used until it is, and a message above the preview says so.
- The defaults given in the rest of this document are those of a new installation.

### New versions

- The app can show a message with a link when a newer version has been released. It does not download or install anything, as the releases are not signed. This is all that it uses the internet for.
- It asks first, over the rest of the window: **Check for new versions** or **Do not check**. Nothing is sent before the user agrees. Closing the question is not an answer, so it comes back the next time the app opens. Existing installations are asked too.
- The answer can be changed under **Settings > General**, and counts once the settings are closed. It is `check for new versions` in the settings file: `ask`, `on` or `off`. If the file could not be read properly, the app does not ask until closing the settings has repaired it.
- When it is on, the app checks once each time it opens. It asks `https://github.com/TimMurphy/gridfinity-generator/releases/latest` where the page of the latest release is, and does not open that page. Drafts and pre-releases do not count.
- GitHub sees the user's IP address, as any website does. The app sends nothing else about the user: no version, system details or cookies, and the same name, `gridfinity-generator`, for everyone.
- The check runs in the background for at most about 10 seconds, and does not delay opening or closing the app. If it fails, as when offline, the app says nothing.
- The reply is not trusted. It has to be the address of a release of this project with a version of exactly three numbers, which are compared as numbers. The link always goes to the address above, and never to one from the reply.
- The message is above the preview until the app closes or checking is switched off. It does not appear while the mouse button is down, as it moves the plan of a shadow box.
- The connection uses [ureq](https://github.com/algesten/ureq) and [rustls](https://github.com/rustls/rustls) with the system's certificates, and any proxy in the usual environment variables.

### Help

- A **Help** button beside **Reset view**, or the F1 key, opens short explanations over the rest of the window. **Close**, Esc, F1 or a click outside closes them.
- There are five topics: basics, parts, photos, shadow boxes, and mouse and keys. Each fits in the smallest window, and scrolls if the app is zoomed in too far for that.
- It opens at the topic that suits the part: photos for an empty shadow box or while a photo is being checked, shadow boxes once there are items, and basics for the rest.
- The help is part of the app, so it works without an internet connection.

### 3D preview

- Fills the space beside the controls, or below them in a small window. A shadow box shares it with the plan.
- Shows the same mesh that is saved, so what you see is what you print.
- Updates as soon as the part or its size changes.
- Starts with the whole part in view, seen from above and to one side, so that the inside is visible.
- Drag to rotate, and scroll or pinch to zoom. A **Reset view** button goes back to the starting view.
- Changing the part or its size fits it in view and keeps the angle. Changing only the label or colours also keeps the zoom.
- Follows the high contrast theme: a dark background, with each face shaded by its direction. In the colours the app starts with, every face of the part has a contrast of at least 3:1 with the background, and so does the text with the top of the tab. Other colours are up to the user.
- Parts are built in the background, and the last one stays on show until the next is ready. The app keeps responding with the largest parts: a 23 × 23 × 142 bin has about 300,000 triangles, and a 23 × 23 baseplate about 430,000. Magnet holes bring those to about 570,000 and 730,000, and a baseplate with screw holes as well has about 840,000. Cutting a part into 25 pieces adds a few percent, and cutting the largest bin into 529 pieces adds about 20%.
- Edges are smoothed.
- Zooming in works like a camera lens, so it never cuts the part open.
- Drawn with wgpu through egui, without adding a 3D engine. It is only drawn again when it changes, as that is slow without a graphics card. If it cannot be drawn, an error is shown in its place and saving still works.
- Viewing only: it does not change the part or the saved file.

## Dimensions

All sizes are in millimetres, with Z pointing up. Parts are centred on the Z axis and stand on `z = 0`.

- **Grid pitch:** 42 mm.
- **Clearance:** bins are 0.5 mm smaller than the grid, so a 1x1 bin is 41.5 mm wide and deep, and each extra grid square adds 42 mm. Baseplates fill the grid exactly.
- **Outside corner radius:** 3.75 mm for bins and 4 mm for baseplates.
- **Height unit:** 7 mm, including the foot. A stacking lip goes on top of the height in units.

The foot, stacking lip and baseplate dimensions match [gridfinity-rebuilt-openscad](https://github.com/kennetek/gridfinity-rebuilt-openscad), which takes them from the specification. They have not been checked with a test print.

### Foot

A solid 1x1 foot. It is 35.6 mm wide at the bottom and 41.5 mm at the top.

| Part of the foot, bottom to top | Height  |
| ------------------------------- | ------- |
| 45 degree chamfer               | 0.8 mm  |
| Straight wall                   | 1.8 mm  |
| 45 degree chamfer               | 2.15 mm |
| Total                           | 4.75 mm |

### Hollow bin

A bin with an open top and an optional [stacking lip](#stacking-lip). Length runs along X and width along Y. There is a foot under every grid square, and the feet join at the top, 4.75 mm up. The rest of the first height unit is solid, with walls above it. There are no dividers, so the inside is one open space. The wall thickness and floor height are our own choices, not figures from the Gridfinity specification.

| Part of the bin         | Size                    |
| ----------------------- | ----------------------- |
| Outside length or width | 42 mm × units - 0.5 mm  |
| Inside length or width  | 42 mm × units - 2.9 mm  |
| Wall thickness          | 1.2 mm                  |
| Inside floor            | 7 mm above the base     |
| Height without the lip  | 2 units (14 mm) or more |

### Stacking lip

A rim round the top of a bin that holds the feet of another bin. It runs round the outside only, with no ridges between grid squares, so it is meant for a bin of the same length and width. Smaller bins would not be held on every side.

| Part of the lip, bottom to top    | Height                            |
| --------------------------------- | --------------------------------- |
| 45 degree slope out from the wall | 1.4 mm, inside the bin            |
| Straight edge                     | 1.2 mm, inside the bin            |
| 45 degree chamfer                 | 0.7 mm                            |
| Straight wall                     | 1.8 mm                            |
| 45 degree chamfer                 | 1.9 mm, before rounding the tip   |
| Total above the bin               | 3.55 mm, or 4.4 mm to a sharp tip |

- The tip is rounded with a radius of 0.6 mm, as published.
- The slope under the lip is there so that it prints without support.
- The lip reaches 2.6 mm in from the outside of the bin, so the opening is 42 mm × units - 5.7 mm, which is 2.8 mm narrower than the inside.
- A stacked bin rests on the slopes of the lip. Its feet go 0.35 mm below the top of the height units, so each stacked bin adds 0.35 mm less than its height in units.

### Label tab

An optional shelf along the whole of one inside wall, with space for one line or column of text.

| Part of the tab                            | Size                  |
| ------------------------------------------ | --------------------- |
| Sticks out from the inside wall            | 15.85 mm              |
| Height of the front edge                   | 1.4 mm                |
| Slope of the underside                     | 36 degrees from level |
| Raised text, recessed, with a stacking lip | 0.1 to 0.8 mm high    |
| Raised text, recessed, with no lip         | 0.1 to 1.2 mm high    |
| Raised text, top or bottom aligned         | 0.1 to 1 mm high      |
| Engraved text                              | 0.1 to 1.2 mm deep    |

There are three positions. The top of the bin includes the stacking lip, if there is one.

| Position       | Top of the tab                   | Bins stack on it         |
| -------------- | -------------------------------- | ------------------------ |
| Recessed       | 1.2 mm below the height in units | Yes, with a stacking lip |
| Top aligned    | Level with the top of the bin    | No                       |
| Bottom aligned | 1.4 mm above the top of the bin  | No                       |

- The depth and slope match gridfinity-rebuilt-openscad, which describes its tab as arbitrarily chosen. The other sizes are our own.
- When recessed, the front edge lines up with the slope under a stacking lip, so the tab is the same with and without a lip.
- When top aligned, the tab fills the stacking lip along its side.
- When bottom aligned, the bottom of the front edge is level with the top of the bin. The outside wall goes up with the tab, level with its top.
- In low bins, the slope reaches the floor before the wall, and the space behind it is solid.
- On a recessed tab, raised text stays clear of a bin stacked on top: by 0.25 mm at the starting height, and by 0.05 mm at the most allowed. With no lip, it can go up to the top of the bin.
- The tab can be on any side. The front is towards negative Y, which faces the viewer in the preview.
- Text is the right way up for someone at the front of the bin, on every side.
- At the back and front, it is one line that reads from left to right. It is centred by the height of capitals, so labels line up from bin to bin.
- On the left and right, it is a column of upright letters that reads from the back to the front. The column is centred, and so is each letter in it. The gap between letters is a quarter of the height of capitals, with 0.6 of that height more between words. An underline goes under each letter.
- Letters that overlap are joined. Outlines that touch at a single point are joined by a square 0.02 mm wide, as a solid cannot hang together by a point.
- Underlines are at least a tenth of the height of capitals, as many fonts ask for lines too thin to print.

### Scoop

An optional curve from one inside wall down to the floor, for sliding small parts out.

| Part of the scoop | Size                                                    |
| ----------------- | ------------------------------------------------------- |
| Shape             | A quarter of a circle, along the whole side             |
| Smallest radius   | 2 mm                                                    |
| Largest radius    | 8.2 mm less than the height in units, but 20 mm at most |

- It is on the side opposite the label tab, or at the front if there is no tab, so the two never meet.
- With a stacking lip, the wall above the scoop is thicker, up to the lip, and comes out level with the lip's edge. Nothing can catch under the lip there.
- With no lip, the curve runs straight into the wall.
- The curve is made of 16 flat strips.
- The sizes are our own choices.

### Shadow box

A solid bin with a pocket in the shape of each item. The outside is the same as a hollow bin's.

| Part of the shadow box                | Size                                         |
| ------------------------------------- | -------------------------------------------- |
| Solid top                             | 1.2 mm below the height in units             |
| Pocket depth                          | 1 mm to 8.2 mm less than the height in units |
| Space round each item                 | 0.5 mm, or 0 to 5 mm if changed              |
| Edge of the solid top left uncut      | 0.5 mm                                       |
| Width of a finger scoop               | 20 mm, or 5 to 100 mm if changed             |
| New scoop past the item, on each side | 10 mm                                        |

- The top is below the rim so that a bin can be stacked on it. It is at the same height with and without a stacking lip.
- The first height unit stays solid under the pockets, as in a hollow bin.
- The sides of pockets are upright. Pockets may overlap, and the deepest one counts where they do.
- A finger scoop is a trough with round ends that is as deep as the pocket along its middle. It curves up to the top over half its width at both ends and along both sides, as a parabola in 8 flat steps.
- Where two finger scoops cross, the line between them is accurate to about one of those steps.
- Pockets that would only touch at a point are joined by a square 0.1 mm wide.
- Outlines are rounded to 0.01 mm.
- The sizes are our own choices.

### Pieces of a bin

A hollow bin or a shadow box can be [cut between its grid squares](#split-for-print-bed). The pieces are made to be glued together.

- Together, the pieces are exactly the shape of the whole bin, and each is a closed solid.
- The cuts are flat and upright. There is no joint, as one would need test prints and the walls are thin, and no wall along a cut, so the inside of a hollow bin stays one open space.
- Pieces of a hollow bin meet along the floor, which is 2.25 mm thick between the feet, and the ends of the walls. Pieces of a shadow box have much more to glue, unless a pocket is in the way.
- Every piece has whole feet, so a baseplate holds the pieces in line while the glue dries.
- Cuts go straight through whatever is in their way: the stacking lip, a label tab with its text, a scoop, pockets and finger scoops. Magnet holes are never cut.
- If the pieces would otherwise touch themselves along a line, as where two cuts meet right at the corner of a pocket, a cut is moved by up to 0.02 mm. The pieces on both sides still fit.
- Glued pieces have not been tested with a print.

### Shapes from photos

- The paper is the largest bright area, if it has four corners. It has to be on a surface that is darker or more colourful than it is.
- Paper with a covered corner, with an edge outside the photo, or with a dark item right across it is not found, rather than found with the wrong size. Two sheets side by side look like one with something across it, so they are not found either.
- The photo is flattened with the corners of the paper, at 4 samples for each millimetre. Whether the paper is upright or on its side is worked out from its corners, for a camera with about the field of view of a phone. This is right even when a steep angle makes the longer side look shorter.
- Items are whatever is darker than the paper in any of red, green or blue. The paper may be brighter on one side than the other, and an item may cover most of it.
- The edge of an item is half way between its own colour and that of the paper, so dark and pale items come out about the same size. Items with several colours stay in one piece. This means that a dark shadow touching an item counts as part of it, unless the sensitivity is lower, and that dark items less than about 1 mm apart can be joined.
- Holes in items are filled in. Anything under 25 mm² is ignored, as is the outer 3 mm of the paper.
- Each item is turned so that its longest straight part, which may be up to 0.2 mm from a straight line, is along X or Y, and its longer side is along X. If that part is under a quarter of the size of the item, as for round items, the smallest rectangle round the item is used instead.
- In made-up photos taken at an angle, with noise and uneven light, items come out within 0.4 mm of their real size. This has not been tested with real photos.
- Known limits: hard shadows, or light that is much stronger on one side, can give the wrong paper or extra items. Photos of 320 pixels or less give items that are too large. A steep angle with a zoomed or very wide lens can swap the paper's length and width. Bent lines from wide lenses are not corrected.

### Baseplate

An open frame with a socket for every grid square. It has no floor, unless it has [magnet holes](#magnet-holes) or [screw holes](#screw-holes). A socket is 36.3 mm wide at the bottom and 42 mm at the top, so neighbouring sockets meet in a sharp ridge.

| Part of the socket, bottom to top | Height  |
| --------------------------------- | ------- |
| Straight wall, for clearance      | 0.35 mm |
| 45 degree chamfer                 | 0.7 mm  |
| Straight wall                     | 1.8 mm  |
| 45 degree chamfer                 | 2.15 mm |
| Total                             | 5 mm    |

- The clearance keeps feet off the table, so that they rest on the upper slopes.
- The ridge between two sockets is 0.25 mm taller than the space between two feet of a larger bin. The published dimensions have the same overlap. That part of the ridge is 0.5 mm wide or less, so it may not print fully, and a larger bin may sit up to 0.25 mm high.

#### Edging

Optional solid strips along the sides of a baseplate, outside the grid squares. Each side has its own width. The app only uses them to [fit a drawer](#fit-to-drawer).

- Edging is as high as the baseplate, including any floor for magnets or screws, and joined to it along its whole length. Bins stay inside their grid squares, so they do not touch it.
- The outside corners keep their radius of 4 mm.
- There is no least width. Thin edging cannot come loose, as it only makes the outer wall of the baseplate thicker. If it is narrower than a printed line, the slicer leaves out the top of it.
- The baseplate is centred with its edging, so the grid is not in the middle if opposite sides differ.

#### Pieces of a baseplate

A baseplate can be [cut between its grid squares](#split-for-print-bed).

- Together, the pieces are exactly the shape of the whole baseplate.
- The cut edges are flat and upright, with square corners, so that the pieces meet. Only the outside corners of the baseplate are rounded.
- The pieces do not lock together. The drawer, screws or the bins across the cuts have to hold them in place. A joint would need test prints.

### Magnet holes

Optional round holes for magnets, four in every grid square. They go up from the bottom of a bin's feet, and down from the floor of a baseplate's sockets.

| Magnet holes                    | Size                                               |
| ------------------------------- | -------------------------------------------------- |
| Default magnet                  | 6 mm wide, 2 mm thick                              |
| Magnet diameter allowed         | 2 to 8 mm                                          |
| Magnet thickness allowed        | 0.5 to 5 mm                                        |
| Diameter of the hole            | 0.5 mm more than the magnet                        |
| Depth of the hole               | 0.4 mm more than the magnet                        |
| Middle of the hole              | 13 mm from the middle of the square, along X and Y |
| Floor under a baseplate's holes | 1 mm                                               |

- The default hole and its position match gridfinity-rebuilt-openscad. The limits and the floor are our own choices.
- The holes stay in the same place whatever the size of the magnet, so that bins and baseplates always line up.
- A bin keeps its outside size, and its floor stays at 7 mm.
- A baseplate gets a floor below its sockets, as thick as the holes are deep and 1 mm more. With the default magnet, that adds 3.4 mm and makes it 8.4 mm high.
- To save plastic, the floor has an opening in the shape of a cross in every square, 2 mm away from the holes.
- The holes are plain, with 32 flat sides and no ribs to grip the magnets, which need glue.

### Screw holes

Optional countersunk holes for screwing a baseplate down from above, one in the middle of every grid square. Only baseplates have them.

| Screw holes                 | Size                                  |
| --------------------------- | ------------------------------------- |
| Default screw               | 3 mm wide, with a head 6 mm wide      |
| Screw diameter allowed      | 2 to 5 mm                             |
| Head diameter allowed       | 1 mm more than the screw, up to 12 mm |
| Diameter of the hole        | 0.4 mm more than the screw            |
| Diameter of the countersink | 0.5 mm more than the head             |
| Slope of the countersink    | 45 degrees                            |
| Floor under the countersink | 1 mm or more                          |

- The sizes are our own choices, for ordinary countersunk screws.
- The head sits just below the floor of the socket, clear of the bins.
- The floor is 1 mm thicker than the countersink is deep. With the default screw, that adds 2.55 mm and makes the baseplate 7.55 mm high. With magnet holes as well, the floor is as thick as the deeper kind of hole needs, so the defaults make it 8.4 mm high.
- The hole is in a bar across the socket, along X, that goes 2 mm past the countersink on each side. The rest of the floor is open to save plastic, apart from a rim and the space round any magnet holes.
- Openings beside the bar that would be less than 1 mm wide are filled in.

## Export

- STL files are binary, in millimetres.
- 3MF files hold one object, in millimetres, with its corner at the origin. A part that is cut has an object for each piece instead.
- In 3MF files, text on a label is a separate part of that object, named `Text`, with its own colour. If the bin is cut, each piece has the text that is on it. Raised text stands on the tab, and engraved text fills its holes level with the tab. To leave the holes empty, delete that part in the slicer.
- STL holds one mesh without colours, so raised text is joined to the bin and engraved text is left as empty holes.
- 3MF files are compressed, and slicers do not have to guess the units as they do with STL.
- OrcaSlicer 2.5.4 reads a 3 × 2 × 3 bin, with and without a stacking lip, and a 3 × 2 baseplate, in both formats, as one closed part of the right size. It also reads STL files of that bin with a label tab in every position, with raised and engraved text, with and without a lip, and a 3 × 2 × 4 bin with a scoop, with and without a tab and a lip. With magnet holes, it reads a 3 × 2 × 3 bin and a 3 × 2 baseplate the same way, in both formats. OrcaSlicer 2.5.5 does the same for a 3 × 2 baseplate with screw holes, with and without magnet holes, and for a 4 × 2 × 3 shadow box with overlapping pockets.
- PrusaSlicer 2.7.2 reads baseplates cut into 2, 4, 25 and 529 pieces from 3MF as that many closed objects with their names, each small enough for the bed. From STL, it reads those of 2 and 4 pieces as one object with that many closed parts. It reads a 6 × 6 × 4 bin with a label, a scoop and magnet holes, and a 6 × 6 × 4 shadow box with a pocket across both cuts, each in 4 pieces, in the same way from both formats.

## Releases

- The first version was 0.0.1, which did not start on Windows without a graphics driver. 0.0.2 fixes that. The next one is 0.0.3. The app and the library share one version, in `Cargo.toml`.
- A release is started by hand on GitHub, with its version. It stops if that is not the version in `Cargo.toml`, if it has been released already, or if it is not made from `main`.
- Each release has a tag such as `v0.0.1`, checksums and one file for each system:

| System  | Processor          | File                         |
| ------- | ------------------ | ---------------------------- |
| Linux   | x86-64             | `.tar.gz` with the program   |
| Windows | x86-64             | `.zip` with the program      |
| macOS   | x86-64 and Apple's | `.zip` with one app for both |

- The Linux version is built on Ubuntu 22.04, so it needs glibc 2.35 or later. The macOS version is for macOS 11 or later. The Windows version does not need the Visual C++ runtime to be installed.
- Each file has a `licences` folder with the licences of the app, of every library in it and of Rust's own library. The list is made for each release, and a library with a licence that is not in [about.toml](.github/licences/about.toml) stops it.
- The release notes start by saying that the macOS version has not been tested. This stays until someone has used it. The Linux and Windows versions work.
- The Windows and macOS versions are not signed by a known developer, so those systems warn about them.
- Before a release, all tests also run on Windows and macOS. There, a stand-in for a slicer is registered for 3MF files, to check that **Send to slicer** opens it with the file. The finished app is also started on both, on Windows without a graphics card, and must show its window.
- Pull requests that change the release or the libraries build the files as well, but do not publish them.

## Quality

- Every shape must be watertight, with normals facing outwards and the right overall size and volume. Tests check this on the exported STL, as a slicer would read it.
- Changes reach `main` through pull requests only.
- CI must pass before merging: formatting, lint with warnings as errors, compile and all tests.
