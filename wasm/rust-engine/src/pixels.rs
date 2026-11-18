use wasm_bindgen::prelude::*;

use crate::formules;
use crate::water_config::WaterConfig;

const STRIDE: usize = 4;
/// Pixels in one wave section when this is a square: 1, 4, 9, 16, 64.
/// Any other value is the section side in pixels, so 2 is a 2×2 block.
const GROUP: usize = 1;
/// Below this, the surface is flat enough that another step does not change the picture.
const REST_HEIGHT: f32 = 2.0e-3;
const REST_SPEED: f32 = 5.0e-3;
/// The eight pixels that share a side or a corner, closest first by rows.
const NEAREST: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// One screen pixel is `x`, `y`, `z`, then horizontal speed.
/// Four floats keep the buffer an RGBA float texture.
/// Pixel `(px, py)` starts at `(py * width + px) * 4`.
/// `py = 0` is the bottom row, matching `gl_FragCoord`.
/// `x` and `z` are pixel centers measured from the middle of the screen.
/// `y` is the surface height η: up toward the camera, down away from it.
/// The fourth float is the horizontal speed, hypot(velocity_x, velocity_z).
/// Height and flow belong to a section of `GROUP` pixels. Every pixel of a
/// section shows the same pair. `step` does not reallocate, so `ptr()` stays valid.
///
/// `velocity_x` of a section is the flow through its +x face, toward larger x.
/// `velocity_z` is the flow through its +z face, toward larger z.
/// The face on the outer wall stays at zero, so the wave reflects and the volume stays in.
#[wasm_bindgen]
pub struct Pixels {
    width: u32,
    height: u32,
    side: u32,
    sections_x: u32,
    sections_y: u32,
    heights: Vec<f32>,
    velocity_x: Vec<f32>,
    velocity_z: Vec<f32>,
    next_height: Vec<f32>,
    next_velocity_x: Vec<f32>,
    next_velocity_z: Vec<f32>,
    curvature: Vec<f32>,
    hits: Vec<f32>,
    pending_hit: bool,
    awake: bool,
    values: Vec<f32>,
    /// Half-float height and speed for every screen pixel. This is the texture
    /// uploaded each frame: two u16 values, height then speed.
    display: Vec<u16>,
}

#[wasm_bindgen]
impl Pixels {
    #[wasm_bindgen(constructor)]
    pub fn new(width: u32, height: u32) -> Pixels {
        let width = width.max(1);
        let height = height.max(1);
        let side = section_side();
        let sections_x = (width + side - 1) / side;
        let sections_y = (height + side - 1) / side;
        let section_count = sections_x as usize * sections_y as usize;
        let count = (width as usize).saturating_mul(height as usize) * STRIDE;
        let mut pixels = Pixels {
            width,
            height,
            side,
            sections_x,
            sections_y,
            heights: vec![0.0; section_count],
            velocity_x: vec![0.0; section_count],
            velocity_z: vec![0.0; section_count],
            next_height: vec![0.0; section_count],
            next_velocity_x: vec![0.0; section_count],
            next_velocity_z: vec![0.0; section_count],
            curvature: vec![0.0; section_count],
            hits: vec![0.0; section_count],
            pending_hit: false,
            awake: false,
            values: vec![0.0; count],
            display: vec![0; (width as usize).saturating_mul(height as usize) * 2],
        };
        pixels.write_pixels();
        pixels
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Byte offset of the pixel buffer inside Wasm memory.
    pub fn ptr(&self) -> u32 {
        self.values.as_ptr() as u32
    }

    /// Number of `f32` values: `x`, `y`, `z`, horizontal speed for every screen pixel.
    pub fn len(&self) -> u32 {
        self.values.len() as u32
    }

    /// Byte offset of the half-float texture: height, then horizontal speed, per pixel.
    pub fn display_ptr(&self) -> u32 {
        self.display.as_ptr() as u32
    }

    /// Number of `u16` values in the half-float texture.
    pub fn display_len(&self) -> u32 {
        self.display.len() as u32
    }

    /// Advances the shallow-water state by `delta` seconds and writes every pixel.
    /// `false` means the surface is at rest, so the page can stop asking for frames.
    pub fn step(&mut self, delta: f32, config: &WaterConfig) -> bool {
        let dt = formules::step_delta(delta);
        // The first frame after the loop was asleep reports a zero delta.
        // Keep the loop alive so the next frame can move the water.
        if dt == 0.0 {
            return self.awake || self.pending_hit;
        }
        self.take_hits();
        let spacing = self.side as f32;
        let (substeps, sub_dt) = formules::split_step(
            spacing,
            config.gravity,
            config.depth,
            config.surface_tension,
            dt,
        );
        for _ in 0..substeps {
            self.advance(config, spacing, sub_dt);
        }
        self.awake = self.write_motion();
        self.awake
    }

    /// `points` are pixel indices, `py * width + px`.
    /// A section receives `force` once when any of its pixels is listed.
    /// `force` is the surface displacement added to that section.
    pub fn click(&mut self, points: &[u32], force: f32) {
        let pixel_count = self.width.saturating_mul(self.height);
        for &index in points {
            if index >= pixel_count {
                continue;
            }
            let px = index % self.width;
            let py = index / self.width;
            let section = (py / self.side) * self.sections_x + px / self.side;
            self.hits[section as usize] = force;
            self.pending_hit = true;
        }
    }

    /// Pixel index `py * width + px` for the eight touching pixels that stay on screen.
    pub fn nearest(&self, px: u32, py: u32) -> Vec<u32> {
        self.collect(px, py, None)
    }

    /// Nearest pixels that lie strictly outside the circle.
    /// `(cx, cy)` and `radius` use the same pixel coordinates as `px` and `py`.
    pub fn nearest_outside(&self, px: u32, py: u32, cx: f32, cy: f32, radius: f32) -> Vec<u32> {
        self.collect(px, py, Some((cx, cy, radius)))
    }
}

fn hypot2(x: f32, z: f32) -> f32 {
    (x * x + z * z).sqrt()
}

/// IEEE-754 half float, round to nearest. Subnormals flush to zero.
fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let mag = bits & 0x7fff_ffff;
    if mag > 0x7f80_0000 {
        return sign | 0x7e00;
    }
    if mag >= 0x4780_0000 {
        return sign | 0x7c00;
    }
    if mag < 0x3880_0000 {
        return sign;
    }
    let mant = mag & 0x7fffff;
    let exp = ((mag >> 23) as i32) - 112;
    let rounded = mant + 0x0000_1000;
    let (exp, mant) = if rounded & 0x0080_0000 != 0 {
        (exp + 1, 0)
    } else {
        (exp, rounded)
    };
    if exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
}

fn note_peak(peak_height: &mut f32, peak_speed: &mut f32, height: f32, speed: f32) {
    let height = height.abs();
    if height > *peak_height {
        *peak_height = height;
    }
    if speed > *peak_speed {
        *peak_speed = speed;
    }
}

fn still_moving(peak_height: f32, peak_speed: f32) -> bool {
    peak_height > REST_HEIGHT || peak_speed > REST_SPEED
}

fn store_pixel(values: &mut [f32], display: &mut [u16], index: usize, height: f32, speed: f32) {
    let base = index * STRIDE;
    values[base + 1] = height;
    values[base + 3] = speed;
    let slot = index * 2;
    display[slot] = f32_to_f16(height);
    display[slot + 1] = f32_to_f16(speed);
}

fn section_side() -> u32 {
    let group = (GROUP as u32).max(1);
    let mut side = 1u32;
    while side.saturating_mul(side) < group {
        side += 1;
    }
    if side.saturating_mul(side) == group {
        side
    } else {
        group
    }
}

impl Pixels {
    fn take_hits(&mut self) {
        if !self.pending_hit {
            return;
        }
        self.pending_hit = false;
        for (height, hit) in self.heights.iter_mut().zip(self.hits.iter_mut()) {
            if *hit != 0.0 {
                *height += *hit;
                *hit = 0.0;
            }
        }
    }

    fn advance(&mut self, config: &WaterConfig, spacing: f32, dt: f32) {
        if config.surface_tension > 0.0 {
            self.fill_curvature(spacing);
        }
        self.accelerate(config, spacing, dt);
        self.transport(config.depth, spacing, dt);
        std::mem::swap(&mut self.heights, &mut self.next_height);
        std::mem::swap(&mut self.velocity_x, &mut self.next_velocity_x);
        std::mem::swap(&mut self.velocity_z, &mut self.next_velocity_z);
    }

    fn fill_curvature(&mut self, spacing: f32) {
        let nx = self.sections_x as usize;
        let ny = self.sections_y as usize;
        let scale = 1.0 / (spacing * spacing);
        for y in 0..ny {
            for x in 0..nx {
                let index = y * nx + x;
                let center = self.heights[index];
                let left = if x > 0 {
                    self.heights[index - 1]
                } else {
                    center
                };
                let right = if x + 1 < nx {
                    self.heights[index + 1]
                } else {
                    center
                };
                let down = if y > 0 {
                    self.heights[index - nx]
                } else {
                    center
                };
                let up = if y + 1 < ny {
                    self.heights[index + nx]
                } else {
                    center
                };
                self.curvature[index] = (left + right + down + up - 4.0 * center) * scale;
            }
        }
    }

    /// New face velocities from the current surface. Walls stay at zero.
    fn accelerate(&mut self, config: &WaterConfig, spacing: f32, dt: f32) {
        let nx = self.sections_x as usize;
        let ny = self.sections_y as usize;
        let gravity = config.gravity.max(0.0);
        let tension = config.surface_tension;
        let decay = formules::flow_decay(config.damping, dt);
        if tension > 0.0 {
            self.accelerate_with_tension(gravity, tension, decay, spacing, dt);
            return;
        }
        if nx == 0 || ny == 0 {
            return;
        }
        let scale = -gravity / spacing.max(1.0) * dt;
        let heights = &self.heights;
        let velocity_x = &self.velocity_x;
        let velocity_z = &self.velocity_z;
        let next_x = &mut self.next_velocity_x;
        let next_z = &mut self.next_velocity_z;
        for y in 0..ny {
            let row = y * nx;
            for x in 0..nx - 1 {
                let index = row + x;
                let delta_h = heights[index + 1] - heights[index];
                next_x[index] = (velocity_x[index] + delta_h * scale) * decay;
            }
            next_x[row + nx - 1] = 0.0;
        }
        for y in 0..ny - 1 {
            let row = y * nx;
            let above = row + nx;
            for x in 0..nx {
                let index = row + x;
                let delta_h = heights[above + x] - heights[index];
                next_z[index] = (velocity_z[index] + delta_h * scale) * decay;
            }
        }
        let top = (ny - 1) * nx;
        for x in 0..nx {
            next_z[top + x] = 0.0;
        }
    }

    fn accelerate_with_tension(
        &mut self,
        gravity: f32,
        tension: f32,
        decay: f32,
        spacing: f32,
        dt: f32,
    ) {
        let nx = self.sections_x as usize;
        let ny = self.sections_y as usize;
        for y in 0..ny {
            for x in 0..nx {
                let index = y * nx + x;
                if x + 1 < nx {
                    let accel = formules::flow_acceleration(
                        self.heights[index],
                        self.heights[index + 1],
                        self.curvature[index],
                        self.curvature[index + 1],
                        gravity,
                        tension,
                        spacing,
                    );
                    self.next_velocity_x[index] =
                        formules::next_flow(self.velocity_x[index], accel, decay, dt);
                } else {
                    self.next_velocity_x[index] = 0.0;
                }
                if y + 1 < ny {
                    let accel = formules::flow_acceleration(
                        self.heights[index],
                        self.heights[index + nx],
                        self.curvature[index],
                        self.curvature[index + nx],
                        gravity,
                        tension,
                        spacing,
                    );
                    self.next_velocity_z[index] =
                        formules::next_flow(self.velocity_z[index], accel, decay, dt);
                } else {
                    self.next_velocity_z[index] = 0.0;
                }
            }
        }
    }

    /// New heights from the face velocities just computed. One flux serves both neighbors.
    fn transport(&mut self, depth: f32, spacing: f32, dt: f32) {
        let nx = self.sections_x as usize;
        let ny = self.sections_y as usize;
        if nx == 0 || ny == 0 {
            return;
        }
        let heights = &self.heights;
        let flow_x = &self.next_velocity_x;
        let flow_z = &self.next_velocity_z;
        let next = &mut self.next_height;
        for x in 1..nx {
            next[x] = formules::next_height(
                heights[x],
                flow_x[x - 1],
                flow_x[x],
                0.0,
                flow_z[x],
                depth,
                spacing,
                dt,
            );
        }
        next[0] = formules::next_height(heights[0], 0.0, flow_x[0], 0.0, flow_z[0], depth, spacing, dt);
        for y in 1..ny {
            let row = y * nx;
            let down = row - nx;
            next[row] = formules::next_height(
                heights[row],
                0.0,
                flow_x[row],
                flow_z[down],
                flow_z[row],
                depth,
                spacing,
                dt,
            );
            for x in 1..nx {
                let index = row + x;
                next[index] = formules::next_height(
                    heights[index],
                    flow_x[index - 1],
                    flow_x[index],
                    flow_z[down + x],
                    flow_z[index],
                    depth,
                    spacing,
                    dt,
                );
            }
        }
    }

    fn write_pixels(&mut self) {
        let origin_x = self.width as f32 * 0.5;
        let origin_z = self.height as f32 * 0.5;
        for py in 0..self.height {
            let z = py as f32 + 0.5 - origin_z;
            let row = (py * self.width) as usize * STRIDE;
            for px in 0..self.width {
                let base = row + px as usize * STRIDE;
                self.values[base] = px as f32 + 0.5 - origin_x;
                self.values[base + 1] = 0.0;
                self.values[base + 2] = z;
                self.values[base + 3] = 0.0;
            }
        }
    }

    fn write_motion(&mut self) -> bool {
        let nx = self.sections_x as usize;
        if self.side == 1 {
            return self.write_unit_motion(nx);
        }
        let mut peak_height = 0.0f32;
        let mut peak_speed = 0.0f32;
        let side = self.side;
        let width = self.width;
        let sections_x = self.sections_x;
        for py in 0..self.height {
            let sy = py / side;
            let row = (py * self.width) as usize * STRIDE;
            let mut px = 0;
            while px < width {
                let sx = px / side;
                let section = (sy * sections_x + sx) as usize;
                let height = self.heights[section];
                let speed = self.speed_at(section, nx);
                note_peak(&mut peak_height, &mut peak_speed, height, speed);
                let end = ((sx + 1) * side).min(width);
                let mut base = row + px as usize * STRIDE;
                let stop = row + end as usize * STRIDE;
                let mut pixel = (py * width + px) as usize;
                while base < stop {
                    self.values[base + 1] = height;
                    self.values[base + 3] = speed;
                    let slot = pixel * 2;
                    self.display[slot] = f32_to_f16(height);
                    self.display[slot + 1] = f32_to_f16(speed);
                    base += STRIDE;
                    pixel += 1;
                }
                px = end;
            }
        }
        still_moving(peak_height, peak_speed)
    }

    fn write_unit_motion(&mut self, nx: usize) -> bool {
        let ny = self.sections_y as usize;
        if nx == 0 || ny == 0 {
            return false;
        }
        let mut peak_height = 0.0f32;
        let mut peak_speed = 0.0f32;
        let heights = &self.heights;
        let vx = &self.velocity_x;
        let vz = &self.velocity_z;
        let values = &mut self.values;
        let display = &mut self.display;
        for x in 0..nx {
            let left = if x == 0 { 0.0 } else { vx[x - 1] };
            let speed = hypot2(0.5 * (left + vx[x]), 0.5 * vz[x]);
            note_peak(&mut peak_height, &mut peak_speed, heights[x], speed);
            store_pixel(values, display, x, heights[x], speed);
        }
        for y in 1..ny {
            let row = y * nx;
            let down = row - nx;
            let speed = hypot2(0.5 * vx[row], 0.5 * (vz[down] + vz[row]));
            note_peak(&mut peak_height, &mut peak_speed, heights[row], speed);
            store_pixel(values, display, row, heights[row], speed);
            for x in 1..nx {
                let index = row + x;
                let speed = hypot2(
                    0.5 * (vx[index - 1] + vx[index]),
                    0.5 * (vz[down + x] + vz[index]),
                );
                note_peak(&mut peak_height, &mut peak_speed, heights[index], speed);
                store_pixel(values, display, index, heights[index], speed);
            }
        }
        still_moving(peak_height, peak_speed)
    }

    fn speed_at(&self, index: usize, nx: usize) -> f32 {
        let x = index % nx;
        let flow_left = if x > 0 {
            self.velocity_x[index - 1]
        } else {
            0.0
        };
        let flow_down = if index >= nx {
            self.velocity_z[index - nx]
        } else {
            0.0
        };
        let vx = 0.5 * (flow_left + self.velocity_x[index]);
        let vz = 0.5 * (flow_down + self.velocity_z[index]);
        (vx * vx + vz * vz).sqrt()
    }

    fn collect(&self, px: u32, py: u32, outside: Option<(f32, f32, f32)>) -> Vec<u32> {
        let mut found = Vec::with_capacity(NEAREST.len());
        let width = self.width as i32;
        let height = self.height as i32;
        let px = px as i32;
        let py = py as i32;
        if px < 0 || py < 0 || px >= width || py >= height {
            return found;
        }
        for (dx, dy) in NEAREST {
            let nx = px + dx;
            let ny = py + dy;
            if nx < 0 || ny < 0 || nx >= width || ny >= height {
                continue;
            }
            if let Some((cx, cy, radius)) = outside {
                let ddx = nx as f32 - cx;
                let ddy = ny as f32 - cy;
                if ddx * ddx + ddy * ddy <= radius * radius {
                    continue;
                }
            }
            found.push(ny as u32 * self.width + nx as u32);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> WaterConfig {
        WaterConfig::new()
    }

    fn height_at(pixels: &Pixels, px: u32, py: u32) -> f32 {
        let index = (py * pixels.width + px) as usize * STRIDE;
        pixels.values[index + 1]
    }

    fn total(pixels: &Pixels) -> f32 {
        pixels.heights.iter().sum()
    }

    #[test]
    fn each_pixel_has_xyz() {
        let mut pixels = Pixels::new(4, 3);
        let ptr = pixels.ptr();
        pixels.step(1.5, &config());
        assert_eq!(pixels.width(), 4);
        assert_eq!(pixels.height(), 3);
        assert_eq!(pixels.len(), 4 * 3 * 4);
        assert_eq!(pixels.ptr(), ptr);

        let bottom_left = &pixels.values[0..3];
        assert!((bottom_left[0] - (0.5 - 2.0)).abs() < 1.0e-5);
        assert_eq!(bottom_left[1], 0.0);
        assert!((bottom_left[2] - (0.5 - 1.5)).abs() < 1.0e-5);
        assert_eq!(pixels.values[3], 0.0);

        let top_right = (2 * 4 + 3) * 4;
        assert!((pixels.values[top_right] - (3.5 - 2.0)).abs() < 1.0e-5);
        assert_eq!(pixels.values[top_right + 1], 0.0);
        assert!((pixels.values[top_right + 2] - (2.5 - 1.5)).abs() < 1.0e-5);
    }

    #[test]
    fn edge_pixel_splits_nearest_into_inside_and_outside() {
        let pixels = Pixels::new(11, 11);
        let center = 5.0;
        let radius = 3.0;
        let edge_x = 8;
        let edge_y = 5;
        let nearest = pixels.nearest(edge_x, edge_y);
        let outside = pixels.nearest_outside(edge_x, edge_y, center, center, radius);

        assert_eq!(nearest.len(), 8);
        assert!(outside.len() < nearest.len());
        for index in &outside {
            assert!(nearest.contains(index));
            let x = (index % pixels.width()) as f32;
            let y = (index / pixels.width()) as f32;
            let dx = x - center;
            let dy = y - center;
            assert!(dx * dx + dy * dy > radius * radius);
        }
        for index in &nearest {
            if outside.contains(index) {
                continue;
            }
            let x = (index % pixels.width()) as f32;
            let y = (index / pixels.width()) as f32;
            let dx = x - center;
            let dy = y - center;
            assert!(dx * dx + dy * dy <= radius * radius);
        }
        assert_eq!(pixels.nearest(0, 0).len(), 3);
    }

    #[test]
    fn click_lifts_every_pixel_of_the_section_once() {
        let dt = 1.0 / 60.0;
        let side = section_side();
        let mut once = Pixels::new(side * 2, side * 2);
        once.click(&[0], 1.0);
        once.step(dt, &config());

        let mut many = Pixels::new(side * 2, side * 2);
        let mut points = vec![0];
        if side > 1 {
            points.push(1);
            points.push(many.width());
        }
        many.click(&points, 1.0);
        many.click(&[0], 1.0);
        many.step(dt, &config());

        assert!(once.heights.iter().any(|height| *height > 0.0));
        assert_eq!(height_at(&once, side - 1, side - 1), height_at(&once, 0, 0));
        assert!((total(&once) - 1.0).abs() < 1.0e-3);
        assert!((total(&once) - total(&many)).abs() < 1.0e-3);
    }

    #[test]
    fn partial_edge_section_moves_on_its_own() {
        let side = section_side();
        let mut pixels = Pixels::new(side + 2, side.max(1));
        pixels.click(&[side], 1.0);
        pixels.step(1.0 / 60.0, &config());
        assert!((total(&pixels) - 1.0).abs() < 1.0e-3);
        assert!(pixels.heights.iter().any(|height| *height > 0.0));
        if side > 1 {
            assert_eq!(height_at(&pixels, side + 1, 0), height_at(&pixels, side, 0));
        }
    }

    #[test]
    fn neighbor_receives_the_flow() {
        let side = section_side();
        let mut pixels = Pixels::new(side * 2, side * 2);
        pixels.click(&[0], 1.0);
        pixels.step(1.0 / 60.0, &config());
        assert!(height_at(&pixels, side, 0) > 0.0);
        assert!((total(&pixels) - 1.0).abs() < 1.0e-3);
    }

    #[test]
    fn slope_accelerates_toward_the_low_side() {
        let mut pixels = Pixels::new(3, 3);
        pixels.heights[0] = 1.0;
        pixels.advance(&config(), pixels.side as f32, 1.0 / 120.0);
        assert!(pixels.velocity_x[0] > 0.0);
        assert_eq!(pixels.velocity_x[2], 0.0);
        assert_eq!(pixels.velocity_z[6], 0.0);
    }

    #[test]
    fn damping_does_not_change_the_volume() {
        let mut pixels = Pixels::new(8, 8);
        let mut config = config();
        config.damping = 2.0;
        pixels.heights[8 * 3 + 3] = 1.0;
        let before = total(&pixels);
        for _ in 0..30 {
            pixels.step(1.0 / 60.0, &config);
        }
        assert!((total(&pixels) - before).abs() < 1.0e-3);
    }

    #[test]
    fn closed_pool_keeps_a_flat_lift() {
        let mut pixels = Pixels::new(section_side(), section_side());
        pixels.click(&[0], 1.0);
        pixels.step(1.0 / 60.0, &config());
        assert!((height_at(&pixels, 0, 0) - 1.0).abs() < 1.0e-4);
        assert_eq!(pixels.velocity_x[0], 0.0);
        assert_eq!(pixels.velocity_z[0], 0.0);
        pixels.step(1.0 / 60.0, &config());
        assert!((total(&pixels) - 1.0).abs() < 1.0e-4);
    }

    #[test]
    fn tilted_pool_settles_flat_without_losing_water() {
        let mut pixels = Pixels::new(8, 8);
        let mut config = config();
        config.damping = 3.0;
        for y in 0..8 {
            for x in 0..8 {
                pixels.heights[y * 8 + x] = x as f32;
            }
        }
        let before = total(&pixels);
        for _ in 0..240 {
            pixels.step(1.0 / 60.0, &config);
        }
        assert!((total(&pixels) - before).abs() < 1.0e-2);
        let average = before / 64.0;
        for height in &pixels.heights {
            assert!((height - average).abs() < 0.15);
        }
    }

    #[test]
    fn wave_reflects_off_the_wall() {
        let mut pixels = Pixels::new(40, 1);
        let mut config = config();
        config.damping = 0.0;
        pixels.heights[2] = 1.0;
        let mut far = 0.0_f32;
        for _ in 0..40 {
            pixels.step(1.0 / 60.0, &config);
            far = far.max(pixels.heights[30]);
        }
        assert!(far > 0.05, "the wave never reached the far side, height {far}");
        let mut returned = false;
        for _ in 0..80 {
            pixels.step(1.0 / 60.0, &config);
            if pixels.heights[4] > 0.05 {
                returned = true;
                break;
            }
        }
        assert!(returned, "the wave did not come back from the wall");
        assert!((total(&pixels) - 1.0).abs() < 1.0e-2);
    }

    #[test]
    fn two_hits_superpose() {
        let mut both = Pixels::new(16, 16);
        let mut left = Pixels::new(16, 16);
        let mut right = Pixels::new(16, 16);
        let config = config();
        both.click(&[6 * 16 + 4], 0.5);
        both.click(&[6 * 16 + 11], 0.8);
        left.click(&[6 * 16 + 4], 0.5);
        right.click(&[6 * 16 + 11], 0.8);
        for _ in 0..20 {
            both.step(1.0 / 60.0, &config);
            left.step(1.0 / 60.0, &config);
            right.step(1.0 / 60.0, &config);
        }
        for i in 0..both.heights.len() {
            let sum = left.heights[i] + right.heights[i];
            assert!(
                (both.heights[i] - sum).abs() < 1.0e-3,
                "cell {i} both {} sum {sum}",
                both.heights[i]
            );
        }
    }

    #[test]
    fn fine_grid_does_not_explode() {
        let mut pixels = Pixels::new(24, 24);
        let mut config = config();
        config.surface_tension = 25.0;
        pixels.click(&[12 * 24 + 12], 1.0);
        for _ in 0..90 {
            pixels.step(1.0 / 60.0, &config);
        }
        pixels.step(1.0 / 20.0, &config);
        for value in &pixels.values {
            assert!(value.is_finite());
            assert!(value.abs() < 80.0);
        }
        assert!((total(&pixels) - 1.0).abs() < 1.0e-2);
    }
}