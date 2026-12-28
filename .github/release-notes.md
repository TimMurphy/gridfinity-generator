> [!WARNING]
> **Only the Linux version has been tested.** The Windows and macOS versions are built automatically, and nobody has run them yet. They may not work properly, or at all. If you try one, please [say how it went](https://github.com/TimMurphy/gridfinity-generator/issues).

## Download

| System                       | File                                               | Tested |
| ---------------------------- | -------------------------------------------------- | ------ |
| Linux, 64-bit Intel or AMD   | `gridfinity-generator-VERSION-linux-x86_64.tar.gz` | Yes    |
| Windows, 64-bit Intel or AMD | `gridfinity-generator-VERSION-windows-x86_64.zip`  | **No** |
| macOS 11 or later, any Mac   | `gridfinity-generator-VERSION-macos-universal.zip` | **No** |

There is no installer. Unpack the file and run the program in it.

- **Linux:** needs glibc 2.35 or later, as in Ubuntu 22.04.
- **Windows:** the program is not signed, so Windows may warn about it. Choose **More info**, then **Run anyway**.
- **macOS:** the app is not signed by a known developer, so macOS stops it the first time. Go to **System Settings > Privacy & Security** and choose **Open Anyway**.

**Send to slicer** only works on Linux for now. On Windows and macOS, save the part and open the file in your slicer.

The licences of the app and of the libraries in it are in the `licences` folder. On macOS that is inside the app, in `Contents/Resources`. `SHA256SUMS` has the checksums of the files.
