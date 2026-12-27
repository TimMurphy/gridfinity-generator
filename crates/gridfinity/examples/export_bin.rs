//! Writes a hollow 1x1 bin, three units high with a stacking lip, to `bin-1x1x3.stl` in the current directory.

use std::fs::File;
use std::io::{self, BufWriter};

fn main() -> io::Result<()> {
    let path = "bin-1x1x3.stl";
    let options = gridfinity::BinOptions {
        units: gridfinity::BinUnits {
            length: 1,
            width: 1,
            height: 3,
        },
        stacking_lip: true,
        label_tab: None,
        scoop: None,
        magnet: None,
    };
    gridfinity::hollow_bin(&options).write_stl(BufWriter::new(File::create(path)?))?;
    println!("Wrote {path}");
    Ok(())
}
