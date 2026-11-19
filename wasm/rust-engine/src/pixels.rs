use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance)]
    fn now() -> f64;

    #[wasm_bindgen(js_namespace = console)]
    fn log(s: &str);
}

#[cfg(target_arch = "wasm32")]
fn timing_now() -> f64 { now() }
#[cfg(not(target_arch = "wasm32"))]
fn timing_now() -> f64 { 0.0 }

fn report_step_timing(advance_ms: f64, write_ms: f64) {
    #[cfg(target_arch = "wasm32")]
    {
        static mut FRAMES: u32 = 0;
        static mut ADVANCE: f64 = 0.0;
        static mut WRITE: f64 = 0.0;
        unsafe {
            FRAMES += 1;
            ADVANCE += advance_ms;
            WRITE += write_ms;
            if FRAMES == 60 {
                log(&format!("advance {:.2} ms, write {:.2} ms", ADVANCE / 60.0, WRITE / 60.0));
                FRAMES = 0;
                ADVANCE = 0.0;
                WRITE = 0.0;
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = (advance_ms, write_ms); }
}


use crate::formules;
use crate::water_config::WaterConfig;

const STRIDE: usize = 4;
/// Pixels in one wave section when this is a square: 1, 4, 9, 16, 64.
/// Any other value is the section side in pixels, so 2 is a 2×2 block.
const GROUP: usize = 1;
/// Side of a block that sleeps and wakes together. 32 sections.
const CHUNK: usize = 32;
/// Motion below this is treated as rest, so the block can sleep.
const REST: f32 = 1.0e-3;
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

#[derive(Clone, Copy)]
struct Section {
    height: f32,
    velocity: f32,
}

/// One screen pixel is `x`, `y`, `z`, then velocity.
/// Four floats keep the buffer an RGBA float texture.
/// Pixel `(px, py)` starts at `(py * width + px) * 4`.
/// `py = 0` is the bottom row, matching `gl_FragCoord`.
/// `x` and `z` are pixel centers measured from the middle of the screen.
/// `y` is the height: up toward the camera, down away from it.
/// Velocity is how fast `y` is changing. Positive moves up, negative moves down.
/// Height and velocity belong to a section of `GROUP` pixels. Every pixel of a
/// section shows the same pair. `step` does not reallocate, so `ptr()` stays valid.
#[wasm_bindgen]
pub struct Pixels {
    width: u32,
    height: u32,
    side: u32,
    sections_x: u32,
    sections_y: u32,
    chunks_x: u32,
    chunks_y: u32,
    /// Chunks that still have motion. Empty means the whole grid is at rest.
    awake: Vec<u32>,
    chunk_on: Vec<u8>,
    chunk_live: Vec<u8>,
    dirty: Vec<u32>,
    sections: Vec<Section>,
    hits: Vec<f32>,
    samples: Vec<f32>,
    slopes: Vec<f32>,
    next_height: Vec<f32>,
    next_velocity: Vec<f32>,
    values: Vec<f32>,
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
        let chunks_x = (sections_x + CHUNK as u32 - 1) / CHUNK as u32;
        let chunks_y = (sections_y + CHUNK as u32 - 1) / CHUNK as u32;
        let chunk_count = chunks_x as usize * chunks_y as usize;
        let section_count = sections_x as usize * sections_y as usize;
        let count = (width as usize).saturating_mul(height as usize) * STRIDE;
        let mut pixels = Pixels {
            width,
            height,
            side,
            sections_x,
            sections_y,
            chunks_x,
            chunks_y,
            awake: Vec::new(),
            chunk_on: vec![0; chunk_count],
            chunk_live: vec![0; chunk_count],
            dirty: Vec::new(),
            sections: vec![
                Section {
                    height: 0.0,
                    velocity: 0.0,
                };
                section_count
            ],
            hits: vec![0.0; section_count],
            samples: vec![0.0; section_count],
            slopes: vec![0.0; section_count],
            next_height: vec![0.0; section_count],
            next_velocity: vec![0.0; section_count],
            values: vec![0.0; count],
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

    /// Chunks that still have motion.
    pub fn awake_count(&self) -> u32 {
        self.awake.len() as u32
    }

    /// Byte offset of the pixel buffer inside Wasm memory.
    pub fn ptr(&self) -> u32 {
        self.values.as_ptr() as u32
    }

    /// Number of `f32` values: `x`, `y`, `z`, velocity for every screen pixel.
    pub fn len(&self) -> u32 {
        self.values.len() as u32
    }

    /// Advances the wave by `delta` seconds and writes every pixel that moved.
    /// `false` means the grid is at rest, so the page can skip the texture upload.
    /// `config` supplies elasticity, inertia, damping, and dispersion.
    pub fn step(&mut self, delta: f32, config: &WaterConfig) -> bool {
        let dt = formules::step_delta(delta);
        if dt == 0.0 || self.awake.is_empty() {
            return false;
        }
        // The chunk path stays in its own function. A call to it from the
        // full-screen loop stops that loop from being vectorized.
        if self.side == 1 && config.dispersion == 0.0 && self.sparse() {
            self.step_sparse(dt, config);
        } else {
            self.step_full(dt, config);
        }
        true
    }

    #[inline(never)]
    fn step_sparse(&mut self, dt: f32, config: &WaterConfig) {
        let substeps = formules::substep_count(self.side as f32);
        let sub_dt = dt / substeps as f32;
        let advance_started = timing_now();
        for _ in 0..substeps {
            self.advance_chunks(config, sub_dt);
        }
        let advance_ms = timing_now() - advance_started;
        let write_started = timing_now();
        self.write_dirty();
        report_step_timing(advance_ms, timing_now() - write_started);
    }

    #[inline(never)]
    fn step_full(&mut self, dt: f32, config: &WaterConfig) {
        let spacing = self.side as f32;
        let substeps = formules::substep_count(spacing);
        let sub_dt = dt / substeps as f32;
        let advance_started = timing_now();
        for _ in 0..substeps {
            self.advance(config, spacing, sub_dt);
            self.mark_live();
        }
        let advance_ms = timing_now() - advance_started;
        let write_started = timing_now();
        self.dirty.clear();
        self.write_motion();
        report_step_timing(advance_ms, timing_now() - write_started);
    }

    fn advance(&mut self, config: &WaterConfig, spacing: f32, dt: f32) {
        if self.side == 1 && config.dispersion == 0.0 {
            self.advance_unit(config, dt);
            return;
        }
        let count = self.sections.len();
        for i in 0..count {
            self.samples[i] = self.sections[i].height;
        }
        let sections_x = self.sections_x as i32;
        let sections_y = self.sections_y as i32;
        if config.dispersion == 0.0 {
            for sy in 0..sections_y {
                for sx in 0..sections_x {
                    let index = (sy * sections_x + sx) as usize;
                    let pull = pull_at(&self.samples, sections_x, sections_y, sx, sy, spacing);
                    self.integrate(index, pull, 0.0, config, dt);
                }
            }
        } else {
            for sy in 0..sections_y {
                for sx in 0..sections_x {
                    let index = (sy * sections_x + sx) as usize;
                    self.slopes[index] =
                        pull_at(&self.samples, sections_x, sections_y, sx, sy, spacing);
                }
            }
            for sy in 0..sections_y {
                for sx in 0..sections_x {
                    let index = (sy * sections_x + sx) as usize;
                    let (neighbors, count) =
                        neighbor_values(&self.slopes, sections_x, sections_y, sx, sy);
                    let spread = formules::dispersion_pull(
                        self.slopes[index],
                        &neighbors[..count],
                        spacing,
                    );
                    self.integrate(index, self.slopes[index], spread, config, dt);
                }
            }
        }
        self.commit();
    }

    /// One section is one pixel. Interior pixels skip the edge checks.
    #[inline(never)]
    fn advance_unit(&mut self, config: &WaterConfig, dt: f32) {
        let width = self.width as usize;
        let height = self.height as usize;
        let count = width * height;
        for i in 0..count {
            self.samples[i] = self.sections[i].height;
        }
        let gravity = config.gravity;
        let elasticity = config.elasticity;
        let inertia = config.inertia;
        let damping = config.damping;
        let sections_x = self.sections_x as i32;
        let sections_y = self.sections_y as i32;
        let Pixels {
            samples,
            sections,
            hits,
            next_height,
            next_velocity,
            ..
        } = self;

        if width >= 3 && height >= 3 {
            for y in 1..height - 1 {
                let row = y * width;
                for x in 1..width - 1 {
                    let index = row + x;
                    let here = samples[index];
                    let pull = formules::height_pull(
                        here,
                        &[
                            samples[index - width - 1],
                            samples[index - width],
                            samples[index - width + 1],
                            samples[index - 1],
                            samples[index + 1],
                            samples[index + width - 1],
                            samples[index + width],
                            samples[index + width + 1],
                        ],
                        1.0,
                    );
                    let (next_h, next_v) = unit_step(
                        here,
                        sections[index].velocity,
                        pull,
                        hits[index],
                        gravity,
                        elasticity,
                        inertia,
                        damping,
                        dt,
                    );
                    next_height[index] = next_h;
                    next_velocity[index] = next_v;
                }
            }
            for x in 0..width {
                unit_edge(
                    samples, sections, hits, next_height, next_velocity, sections_x, sections_y,
                    x as i32, 0, gravity, elasticity, inertia, damping, dt,
                );
                unit_edge(
                    samples, sections, hits, next_height, next_velocity, sections_x, sections_y,
                    x as i32, (height - 1) as i32, gravity, elasticity, inertia, damping, dt,
                );
            }
            for y in 1..height - 1 {
                unit_edge(
                    samples, sections, hits, next_height, next_velocity, sections_x, sections_y,
                    0, y as i32, gravity, elasticity, inertia, damping, dt,
                );
                unit_edge(
                    samples, sections, hits, next_height, next_velocity, sections_x, sections_y,
                    (width - 1) as i32, y as i32, gravity, elasticity, inertia, damping, dt,
                );
            }
        } else {
            for index in 0..count {
                let sy = (index / width) as i32;
                let sx = (index % width) as i32;
                unit_edge(
                    samples, sections, hits, next_height, next_velocity, sections_x, sections_y,
                    sx, sy, gravity, elasticity, inertia, damping, dt,
                );
            }
        }
        self.commit();
    }

    fn commit(&mut self) {
        for i in 0..self.sections.len() {
            self.sections[i].height = self.next_height[i];
            self.sections[i].velocity = self.next_velocity[i];
            self.hits[i] = 0.0;
        }
    }

    /// A resting chunk only changes when a neighbor moves, so the full-screen
    /// pass looks at awake chunks and the ring around them.
    #[inline(never)]
    fn mark_live(&mut self) {
        let work = self.collect_work();
        self.chunk_live.fill(0);
        let sections_x = self.sections_x as usize;
        for id in work {
            let (x0, y0, x1, y1) = self.chunk_bounds(id as usize);
            let mut live = false;
            'rows: for y in y0..y1 {
                let row = y * sections_x;
                for x in x0..x1 {
                    let section = self.sections[row + x];
                    if section.height.abs() > REST || section.velocity.abs() > REST {
                        live = true;
                        break 'rows;
                    }
                }
            }
            if live {
                self.chunk_live[id as usize] = 1;
            }
        }
        self.rebuild_awake();
    }

    fn integrate(&mut self, index: usize, pull: f32, spread: f32, config: &WaterConfig, dt: f32) {
        let accel = formules::acceleration(
            self.sections[index].height,
            pull,
            spread,
            config.gravity,
            config.elasticity,
            config.dispersion,
            self.hits[index],
        );
        let velocity = formules::next_velocity(
            self.sections[index].velocity,
            accel,
            config.inertia,
            config.damping,
            dt,
        );
        self.next_velocity[index] = velocity;
        self.next_height[index] = formules::next_height(self.sections[index].height, velocity, dt);
    }

    /// `points` are pixel indices, `py * width + px`.
    /// A section receives `force` once when any of its pixels is listed.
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
            self.wake_section(section as usize);
        }
    }

    fn chunk_count(&self) -> usize {
        self.chunks_x as usize * self.chunks_y as usize
    }

    /// The chunk loop does less work only while a few blocks are awake.
    /// Past that it costs more than one full scan, so the frame switches over.
    fn sparse(&self) -> bool {
        self.awake.len() * 16 < self.chunk_count()
    }

    fn chunk_of(&self, section: usize) -> usize {
        let sections_x = self.sections_x as usize;
        let x = section % sections_x;
        let y = section / sections_x;
        (y / CHUNK) * self.chunks_x as usize + (x / CHUNK)
    }

    fn chunk_bounds(&self, chunk: usize) -> (usize, usize, usize, usize) {
        let chunks_x = self.chunks_x as usize;
        let cx = chunk % chunks_x;
        let cy = chunk / chunks_x;
        let x0 = cx * CHUNK;
        let y0 = cy * CHUNK;
        let x1 = (x0 + CHUNK).min(self.sections_x as usize);
        let y1 = (y0 + CHUNK).min(self.sections_y as usize);
        (x0, y0, x1, y1)
    }

    fn wake_chunk(&mut self, chunk: u32) {
        let index = chunk as usize;
        if self.chunk_on[index] == 1 {
            return;
        }
        self.chunk_on[index] = 1;
        self.awake.push(chunk);
    }

    fn wake_section(&mut self, section: usize) {
        if section >= self.sections.len() {
            return;
        }
        self.wake_chunk(self.chunk_of(section) as u32);
    }

    fn rebuild_awake(&mut self) {
        for id in self.awake.drain(..) {
            self.chunk_on[id as usize] = 0;
        }
        let count = self.chunk_live.len();
        for id in 0..count {
            if self.chunk_live[id] == 1 {
                self.wake_chunk(id as u32);
            }
        }
    }

    fn collect_work(&self) -> Vec<u32> {
        let chunks_x = self.chunks_x as i32;
        let chunks_y = self.chunks_y as i32;
        let mut seen = vec![0u8; self.chunk_count()];
        let mut work = Vec::new();
        for &id in &self.awake {
            let cx = (id as i32) % chunks_x;
            let cy = (id as i32) / chunks_x;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nx = cx + dx;
                    let ny = cy + dy;
                    if nx < 0 || ny < 0 || nx >= chunks_x || ny >= chunks_y {
                        continue;
                    }
                    let next = (ny * chunks_x + nx) as usize;
                    if seen[next] == 1 {
                        continue;
                    }
                    seen[next] = 1;
                    work.push(next as u32);
                }
            }
        }
        work
    }

    #[inline(never)]
    fn advance_chunks(&mut self, config: &WaterConfig, dt: f32) {
        let work = self.collect_work();
        for &id in &work {
            if !self.dirty.contains(&id) {
                self.dirty.push(id);
            }
        }
        let sections_x = self.sections_x as usize;
        let sections_y = self.sections_y as usize;
        for &id in &work {
            let (x0, y0, x1, y1) = self.chunk_bounds(id as usize);
            let bx0 = x0.saturating_sub(1);
            let by0 = y0.saturating_sub(1);
            let bx1 = (x1 + 1).min(sections_x);
            let by1 = (y1 + 1).min(sections_y);
            for y in by0..by1 {
                for x in bx0..bx1 {
                    let index = y * sections_x + x;
                    self.samples[index] = self.sections[index].height;
                }
            }
        }
        let gravity = config.gravity;
        let elasticity = config.elasticity;
        let inertia = config.inertia;
        let damping = config.damping;
        let sections_x_i = self.sections_x as i32;
        let sections_y_i = self.sections_y as i32;
        let bounds: Vec<_> = work
            .iter()
            .map(|&id| {
                let (x0, y0, x1, y1) = self.chunk_bounds(id as usize);
                (id, x0, y0, x1, y1)
            })
            .collect();
        let Pixels {
            samples,
            sections,
            hits,
            next_height,
            next_velocity,
            ..
        } = self;
        for &(_id, x0, y0, x1, y1) in &bounds {
            for y in y0..y1 {
                for x in x0..x1 {
                    let sx = x as i32;
                    let sy = y as i32;
                    let edge = sx == 0 || sy == 0 || sx + 1 == sections_x_i || sy + 1 == sections_y_i;
                    if edge {
                        unit_edge(
                            samples,
                            sections,
                            hits,
                            next_height,
                            next_velocity,
                            sections_x_i,
                            sections_y_i,
                            sx,
                            sy,
                            gravity,
                            elasticity,
                            inertia,
                            damping,
                            dt,
                        );
                    } else {
                        let index = y * sections_x + x;
                        let here = samples[index];
                        let pull = formules::height_pull(
                            here,
                            &[
                                samples[index - sections_x - 1],
                                samples[index - sections_x],
                                samples[index - sections_x + 1],
                                samples[index - 1],
                                samples[index + 1],
                                samples[index + sections_x - 1],
                                samples[index + sections_x],
                                samples[index + sections_x + 1],
                            ],
                            1.0,
                        );
                        let (next_h, next_v) = unit_step(
                            here,
                            sections[index].velocity,
                            pull,
                            hits[index],
                            gravity,
                            elasticity,
                            inertia,
                            damping,
                            dt,
                        );
                        next_height[index] = next_h;
                        next_velocity[index] = next_v;
                    }
                }
            }
        }
        for &id in &work {
            let (x0, y0, x1, y1) = self.chunk_bounds(id as usize);
            let mut live = false;
            for y in y0..y1 {
                for x in x0..x1 {
                    let index = y * sections_x + x;
                    let height = self.next_height[index];
                    let velocity = self.next_velocity[index];
                    self.sections[index].height = height;
                    self.sections[index].velocity = velocity;
                    self.hits[index] = 0.0;
                    if height.abs() > REST || velocity.abs() > REST {
                        live = true;
                    }
                }
            }
            self.chunk_live[id as usize] = u8::from(live);
        }
        let old = std::mem::take(&mut self.awake);
        for id in old {
            self.chunk_on[id as usize] = 0;
        }
        for &id in &work {
            if self.chunk_live[id as usize] == 1 {
                self.wake_chunk(id);
            }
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

fn unit_step(
    height: f32,
    velocity: f32,
    pull: f32,
    hit: f32,
    gravity: f32,
    elasticity: f32,
    inertia: f32,
    damping: f32,
    dt: f32,
) -> (f32, f32) {
    let accel = formules::acceleration(height, pull, 0.0, gravity, elasticity, 0.0, hit);
    let velocity = formules::next_velocity(velocity, accel, inertia, damping, dt);
    (formules::next_height(height, velocity, dt), velocity)
}

fn unit_edge(
    samples: &[f32],
    sections: &[Section],
    hits: &[f32],
    next_height: &mut [f32],
    next_velocity: &mut [f32],
    sections_x: i32,
    sections_y: i32,
    sx: i32,
    sy: i32,
    gravity: f32,
    elasticity: f32,
    inertia: f32,
    damping: f32,
    dt: f32,
) {
    let index = (sy * sections_x + sx) as usize;
    let pull = pull_at(samples, sections_x, sections_y, sx, sy, 1.0);
    let (height, velocity) = unit_step(
        samples[index],
        sections[index].velocity,
        pull,
        hits[index],
        gravity,
        elasticity,
        inertia,
        damping,
        dt,
    );
    next_height[index] = height;
    next_velocity[index] = velocity;
}

fn pull_at(
    samples: &[f32],
    sections_x: i32,
    sections_y: i32,
    sx: i32,
    sy: i32,
    spacing: f32,
) -> f32 {
    let (neighbors, count) = neighbor_values(samples, sections_x, sections_y, sx, sy);
    let index = (sy * sections_x + sx) as usize;
    formules::height_pull(samples[index], &neighbors[..count], spacing)
}

fn neighbor_values(
    samples: &[f32],
    sections_x: i32,
    sections_y: i32,
    sx: i32,
    sy: i32,
) -> ([f32; 8], usize) {
    let mut neighbors = [0.0; 8];
    if sx > 0 && sy > 0 && sx + 1 < sections_x && sy + 1 < sections_y {
        let width = sections_x as usize;
        let index = sy as usize * width + sx as usize;
        neighbors = [
            samples[index - width - 1],
            samples[index - width],
            samples[index - width + 1],
            samples[index - 1],
            samples[index + 1],
            samples[index + width - 1],
            samples[index + width],
            samples[index + width + 1],
        ];
        return (neighbors, 8);
    }
    let count = gather(
        sections_x as u32,
        sections_y as u32,
        (sy * sections_x + sx) as usize,
        samples,
        &mut neighbors,
    );
    (neighbors, count)
}

fn gather(
    sections_x: u32,
    sections_y: u32,
    index: usize,
    source: &[f32],
    out: &mut [f32; 8],
) -> usize {
    let sx = (index as u32 % sections_x) as i32;
    let sy = (index as u32 / sections_x) as i32;
    let width = sections_x as i32;
    let height = sections_y as i32;
    let mut count = 0;
    for (dx, dy) in NEAREST {
        let x = sx + dx;
        let y = sy + dy;
        if x < 0 || y < 0 || x >= width || y >= height {
            continue;
        }
        out[count] = source[(y as u32 * sections_x + x as u32) as usize];
        count += 1;
    }
    count
}

impl Pixels {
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

    fn write_dirty(&mut self) {
        let dirty = std::mem::take(&mut self.dirty);
        for id in dirty {
            self.write_chunk(id);
        }
    }

    fn write_chunk(&mut self, id: u32) {
        let (x0, y0, x1, y1) = self.chunk_bounds(id as usize);
        let side = self.side;
        let sections_x = self.sections_x as usize;
        for sy in y0..y1 {
            for sx in x0..x1 {
                let section = sy * sections_x + sx;
                let height = self.sections[section].height;
                let velocity = self.sections[section].velocity;
                let px0 = sx as u32 * side;
                let py0 = sy as u32 * side;
                let px1 = (px0 + side).min(self.width);
                let py1 = (py0 + side).min(self.height);
                for py in py0..py1 {
                    let row = py as usize * self.width as usize * STRIDE;
                    for px in px0..px1 {
                        let base = row + px as usize * STRIDE;
                        self.values[base + 1] = height;
                        self.values[base + 3] = velocity;
                    }
                }
            }
        }
    }

    fn write_motion(&mut self) {
        if self.side == 1 {
            for (index, section) in self.sections.iter().enumerate() {
                let base = index * STRIDE;
                self.values[base + 1] = section.height;
                self.values[base + 3] = section.velocity;
            }
            return;
        }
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
                let height = self.sections[section].height;
                let velocity = self.sections[section].velocity;
                let end = ((sx + 1) * side).min(width);
                let mut base = row + px as usize * STRIDE;
                let stop = row + end as usize * STRIDE;
                while base < stop {
                    self.values[base + 1] = height;
                    self.values[base + 3] = velocity;
                    base += STRIDE;
                }
                px = end;
            }
        }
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
        many.step(dt, &config());

        assert!(height_at(&once, 0, 0) > 0.0);
        assert_eq!(height_at(&once, side - 1, side - 1), height_at(&once, 0, 0));
        assert!(height_at(&once, side, 0) < height_at(&once, 0, 0));
        assert!((height_at(&once, 0, 0) - height_at(&many, 0, 0)).abs() < 1.0e-5);
    }

    #[test]
    fn partial_edge_section_moves_on_its_own() {
        let side = section_side();
        let mut pixels = Pixels::new(side + 2, side.max(1));
        pixels.click(&[side], 1.0);
        pixels.step(1.0 / 60.0, &config());
        assert!(height_at(&pixels, 0, 0).abs() < height_at(&pixels, side, 0));
        assert!(height_at(&pixels, side, 0) > 0.0);
        if side > 1 {
            assert_eq!(height_at(&pixels, side + 1, 0), height_at(&pixels, side, 0));
        }
    }

    #[test]
    fn neighbor_rises_on_the_next_step() {
        let side = section_side();
        let mut pixels = Pixels::new(side * 2, side * 2);
        let dt = 1.0 / 60.0;
        pixels.click(&[0], 1.0);
        pixels.step(dt, &config());
        let hit = height_at(&pixels, 0, 0);
        pixels.step(dt, &config());
        assert!(height_at(&pixels, side, 0) > 0.0);
        assert!(hit > 0.0);
    }

    #[test]
    fn fine_grid_does_not_explode() {
        let mut pixels = Pixels::new(24, 24);
        let config = config();
        pixels.click(&[12 * 24 + 12], 1.0);
        for _ in 0..90 {
            pixels.step(1.0 / 60.0, &config);
        }
        pixels.step(1.0 / 20.0, &config);
        for value in &pixels.values {
            assert!(value.is_finite());
            assert!(value.abs() < 80.0);
        }
    }

    #[test]
    fn resting_grid_stays_asleep() {
        let mut pixels = Pixels::new(70, 40);
        assert!(!pixels.step(1.0 / 60.0, &config()));
        assert_eq!(height_at(&pixels, 10, 10), 0.0);
    }

    #[test]
    fn wave_crosses_into_the_next_chunk_only() {
        let mut pixels = Pixels::new(160, 128);
        pixels.click(&[31], 1.0);
        let dt = 1.0 / 60.0;
        pixels.step(dt, &config());
        pixels.step(dt, &config());
        assert!(height_at(&pixels, 32, 0) > 0.0);
        assert_eq!(height_at(&pixels, 159, 0), 0.0);
    }

    #[test]
    fn flat_section_falls_toward_zero() {
        let mut pixels = Pixels::new(section_side(), section_side());
        pixels.sections[0].height = 1.0;
        pixels.wake_section(0);
        pixels.step(1.0 / 60.0, &config());
        let height = pixels.sections[0].height;
        assert!(height < 1.0);
        assert!(height > 0.0);
    }

    #[test]
    fn lone_section_keeps_going_without_a_bounce() {
        let mut pixels = Pixels::new(section_side(), section_side());
        let dt = 1.0 / 60.0;
        pixels.click(&[0], 1.0);
        pixels.step(dt, &config());
        let speed = pixels.values[3];
        assert!(speed > 0.0);
        pixels.step(dt, &config());
        assert!(pixels.values[3] < speed);
        assert!(height_at(&pixels, 0, 0) > 0.0);
    }
}