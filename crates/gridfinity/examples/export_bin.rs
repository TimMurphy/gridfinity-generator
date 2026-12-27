//! Writes a hollow 1x1 bin, three units high, to `bin-1x1x3.stl` in the current directory.

use std::fs::File;
use std::io::{self, BufWriter};

fn main() -> io::Result<()> {
    let path = "bin-1x1x3.stl";
    gridfinity::hollow_bin(3).write_stl(BufWriter::new(File::create(path)?))?;
    println!("Wrote {path}");
    Ok(())
}
