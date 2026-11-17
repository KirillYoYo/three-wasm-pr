use wasm_bindgen::prelude::*;

/// Tunable water parameters. Fields are readable and writable from JavaScript.
#[wasm_bindgen]
pub struct WaterConfig {
    /// How strongly height is pulled toward zero, without looking at neighbors.
    pub gravity: f32,
    /// How strongly a height difference is passed to neighboring sections.
    pub elasticity: f32,
    /// How hard it is to change the speed of motion.
    pub inertia: f32,
    /// How quickly motion loses energy.
    pub damping: f32,
    /// How much short and long waves travel at different speeds.
    pub dispersion: f32,
}

#[wasm_bindgen]
impl WaterConfig {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WaterConfig {
        WaterConfig {
            gravity: 12.0,
            elasticity: 70.0,
            inertia: 1.0,
            damping: 1.0,
            dispersion: 0.0,
        }
    }
}