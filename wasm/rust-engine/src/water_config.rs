use wasm_bindgen::prelude::*;

/// Tunable shallow-water parameters. Fields are readable and writable from JavaScript.
/// Elasticity is not a parameter: the motion and volume equations carry the wave.
#[wasm_bindgen]
pub struct WaterConfig {
    /// Free-fall acceleration. Multiplies the surface slope to accelerate the flow.
    pub gravity: f32,
    /// Mean water depth. Scales how much horizontal flow raises or lowers the surface.
    /// The same length unit as the grid step, which is one pixel at `GROUP = 1`.
    pub depth: f32,
    /// How quickly horizontal velocity loses speed. It does not add or remove water.
    pub damping: f32,
    /// Surface tension. Zero leaves the gravity wave unchanged.
    /// A positive value makes shorter waves travel differently.
    pub surface_tension: f32,
}

#[wasm_bindgen]
impl WaterConfig {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WaterConfig {
        WaterConfig {
            gravity: 9.81,
            // sqrt(gravity * depth) is the wave speed in pixels per second.
            // 400 keeps a one-pixel grid inside two substeps at 60 fps.
            depth: 400.0,
            damping: 0.35,
            surface_tension: 0.0,
        }
    }
}
