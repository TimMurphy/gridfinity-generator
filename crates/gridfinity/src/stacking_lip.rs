use std::f64::consts::{FRAC_PI_4, FRAC_PI_8, SQRT_2};

use crate::foot::FOOT_RADIUS;

/// How far a stacking lip rises above the rest of the bin.
pub const STACKING_LIP_HEIGHT: f64 = ROUNDING_CENTRE + ROUNDING;

// The profile from bottom to top, seen from inside the bin. All slopes are at 45
// degrees, so each one's height is also how far it moves the surface out.
const LOWER_CHAMFER: f64 = 0.7;
const STRAIGHT: f64 = 1.8;
const UPPER_CHAMFER: f64 = 1.9;

/// Height of the upright edge under the lowest chamfer. Below that, the lip
/// slopes back to the wall, so that it prints without support.
pub(crate) const EDGE: f64 = 1.2;

/// Corner radius of the upright wall in the middle.
const WAIST: f64 = FOOT_RADIUS - UPPER_CHAMFER;
/// Corner radius of the opening, where the lip is narrowest.
pub(crate) const NARROWEST: f64 = WAIST - LOWER_CHAMFER;

/// Radius that rounds off the sharp tip, where the upper chamfer would meet the
/// outside of the bin.
const ROUNDING: f64 = 0.6;
/// Height of the centre of that curve. The curve touches the outside wall at
/// this height, which is the radius divided by tan(22.5 degrees) below the tip.
const ROUNDING_CENTRE: f64 = LOWER_CHAMFER + STRAIGHT + UPPER_CHAMFER - ROUNDING * (SQRT_2 + 1.0);

/// The outline of a lip on a bin whose walls end at `top`, as heights and corner
/// radii. It goes up the outside and down to the inside wall, which has the
/// corner radius `wall`.
pub(crate) fn stacking_lip(top: f64, wall: f64) -> impl Iterator<Item = (f64, f64)> {
    // From facing straight out to facing square to the upper chamfer.
    const STEPS: u32 = 6;
    const _: () = assert!(STEPS as f64 * FRAC_PI_8 == 3.0 * FRAC_PI_4);
    let rounding = (0..=STEPS).map(move |step| {
        let (sin, cos) = (f64::from(step) * FRAC_PI_8).sin_cos();
        (
            top + ROUNDING_CENTRE + ROUNDING * sin,
            FOOT_RADIUS - ROUNDING + ROUNDING * cos,
        )
    });
    rounding.chain([
        (top + LOWER_CHAMFER + STRAIGHT, WAIST),
        (top + LOWER_CHAMFER, WAIST),
        (top, NARROWEST),
        (top - EDGE, NARROWEST),
        (top - EDGE - (wall - NARROWEST), wall),
    ])
}
