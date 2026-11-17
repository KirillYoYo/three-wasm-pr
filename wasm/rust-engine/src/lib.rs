mod formules;
mod pixels;
mod water;
mod water_config;

use wasm_bindgen::prelude::*;

pub use pixels::Pixels;
pub use water::Water;
pub use water_config::WaterConfig;

#[wasm_bindgen]
pub fn engine_ready() -> bool {
    true
}

/// Plain `f32` arguments and a plain `f32` result. Wasm copies the bits; nothing is allocated.
#[wasm_bindgen]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `Float32Array` in, `Float32Array` out. wasm-bindgen copies the input into the Wasm heap
/// and copies the returned `Vec<f32>` into a new JavaScript array.
#[wasm_bindgen]
pub fn scale_array(values: &[f32], factor: f32) -> Vec<f32> {
    values.iter().map(|value| value * factor).collect()
}

/// Triangle-list positions for a cube centered at the origin.
/// `size` is the edge length. The returned `Vec<f32>` is copied into a `Float32Array`.
#[wasm_bindgen]
pub fn box_positions(size: f32) -> Vec<f32> {
    let h = size * 0.5;
    let mut out = Vec::with_capacity(108);

    // Winding is counter-clockwise when looking at the face from outside.
    quad(&mut out, [-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]);
    quad(&mut out, [h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]);
    quad(&mut out, [h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]);
    quad(&mut out, [-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]);
    quad(&mut out, [-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]);
    quad(&mut out, [-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]);

    out
}

fn quad(out: &mut Vec<f32>, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) {
    for [x, y, z] in [a, b, c, a, c, d] {
        out.extend_from_slice(&[x, y, z]);
    }
}

/// A Rust object that stays in the Wasm heap. JavaScript holds a handle and calls methods.
/// Call `free()` when finished: the handle is not collected by the JavaScript garbage collector.
#[wasm_bindgen]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[wasm_bindgen]
impl Vector3 {
    #[wasm_bindgen(constructor)]
    pub fn new(x: f32, y: f32, z: f32) -> Vector3 {
        Vector3 { x, y, z }
    }

    pub fn length(&self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    pub fn add(&self, other: &Vector3) -> Vector3 {
        Vector3 {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

/// `f32` values stored in the single Wasm linear memory.
/// `ptr()` is a byte offset. JavaScript reads and writes those bytes through
/// `new Float32Array(memory.buffer, ptr, len)` with no copy.
/// The view is valid until this object is freed or the `Vec` reallocates.
/// If Wasm grows its memory, recreate the view from the new `memory.buffer`.
#[wasm_bindgen]
pub struct SharedF32 {
    data: Vec<f32>,
}

#[wasm_bindgen]
impl SharedF32 {
    #[wasm_bindgen(constructor)]
    pub fn new(len: u32) -> SharedF32 {
        SharedF32 {
            data: vec![0.0; len as usize],
        }
    }

    pub fn ptr(&self) -> u32 {
        self.data.as_ptr() as u32
    }

    pub fn len(&self) -> u32 {
        self.data.len() as u32
    }

    pub fn fill(&mut self, value: f32) {
        self.data.fill(value);
    }

    pub fn sum(&self) -> f32 {
        self.data.iter().sum()
    }
}
