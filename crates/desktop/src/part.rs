use gridfinity::{BaseplateUnits, BinOptions, BinUnits, Mesh, baseplate, hollow_bin};

/// Something the app can show and save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Bin(BinOptions),
    Baseplate(BaseplateUnits),
}

impl Part {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        match self {
            Self::Bin(options) => options.outside_size(),
            Self::Baseplate(units) => units.outside_size(),
        }
    }

    pub fn mesh(self) -> Mesh {
        match self {
            Self::Bin(options) => hollow_bin(options),
            Self::Baseplate(units) => baseplate(units),
        }
    }

    /// A name for its file, without an extension.
    pub fn file_stem(self) -> String {
        match self {
            Self::Bin(options) => {
                let BinUnits {
                    length,
                    width,
                    height,
                } = options.units;
                let lip = if options.stacking_lip { "" } else { "-no-lip" };
                format!("bin-{length}x{width}x{height}{lip}")
            }
            Self::Baseplate(BaseplateUnits { length, width }) => {
                format!("baseplate-{length}x{width}")
            }
        }
    }
}
