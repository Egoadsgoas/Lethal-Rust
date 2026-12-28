//! Mechanic port. No game loader, copyrighted game data, or dependency on the demo engine.
pub mod assets;
pub mod quota;
pub mod terminal;

/// Matches the order of comparisons in Unity's Mathf.Clamp.
/// Bounds come from the verified game data/logic, not Rust's stricter f32::clamp.
pub(crate) fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

pub(crate) fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}
