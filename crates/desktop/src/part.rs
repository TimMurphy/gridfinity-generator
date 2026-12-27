use gridfinity::{BaseplateUnits, BinUnits, Mesh, baseplate, hollow_bin};

/// Something the app can show and save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Bin(BinUnits),
    Baseplate(BaseplateUnits),
}

impl Part {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        match self {
            Self::Bin(units) => units.outside_size(),
            Self::Baseplate(units) => units.outside_size(),
        }
    }

    pub fn mesh(self) -> Mesh {
        match self {
            Self::Bin(units) => hollow_bin(units),
            Self::Baseplate(units) => baseplate(units),
        }
    }

    /// A name for its file, without an extension.
    pub fn file_stem(self) -> String {
        match self {
            Self::Bin(BinUnits {
                length,
                width,
                height,
            }) => format!("bin-{length}x{width}x{height}"),
            Self::Baseplate(BaseplateUnits { length, width }) => {
                format!("baseplate-{length}x{width}")
            }
        }
    }
}
