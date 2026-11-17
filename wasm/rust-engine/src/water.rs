use wasm_bindgen::prelude::*;

const TENSION: f32 = 22.0;
const RESTORE: f32 = 2.6;
const DAMPING: f32 = 0.16;
const EDGE_DAMPING: f32 = 14.0;
const SPONGE: f32 = 14.0;
const STRIDE: usize = 5;
/// How long the clicked tile stays down before the rest of the spot follows.
const HIT_DELAY: f32 = 0.45;
const DELAY_PER_DISTANCE: f32 = 0.04;
const HIT_DEPTH: f32 = -1.05;
const WAVE_IMPULSE_SCALE: f32 = 1.7;

struct DelayedImpulse {
    index: u32,
    impulse: f32,
    delay: f32,
}

struct HeldTile {
    index: u32,
    time_left: f32,
}
/// Gaussian width of the wave spring, in tiles. Larger means a longer wave.
const WAVE_SIGMA: f32 = 8.0;
const WAVE_REACH: i32 = 14;
const KERNEL_LEN: usize = 3 * (WAVE_REACH as usize) * (WAVE_REACH as usize + 1);

/// Hex tiles are the water. Each tile has its own height and tilt.
/// `ptr()`/`len()` describe a packed buffer: x, z, height, rotX, rotZ.
/// The buffer address stays put for the life of this object.
#[wasm_bindgen]
pub struct Water {
    cols: u32,
    rows: u32,
    hex_size: f32,
    origin_x: f32,
    origin_z: f32,
    height: Vec<f32>,
    velocity: Vec<f32>,
    output: Vec<f32>,
    kernel_index: Vec<u32>,
    kernel_weight: Vec<f32>,
    pending: Vec<DelayedImpulse>,
    held: Vec<HeldTile>,
}

#[wasm_bindgen]
impl Water {
    #[wasm_bindgen(constructor)]
    pub fn new(cols: u32, rows: u32, hex_size: f32) -> Water {
        let count = (cols * rows) as usize;
        let mut water = Water {
            cols,
            rows,
            hex_size,
            origin_x: 0.0,
            origin_z: 0.0,
            height: vec![0.0; count],
            velocity: vec![0.0; count],
            output: vec![0.0; count * STRIDE],
            kernel_index: Vec::new(),
            kernel_weight: Vec::new(),
            pending: Vec::new(),
            held: Vec::new(),
        };
        water.origin_x = water.raw_center().0;
        water.origin_z = water.raw_center().1;
        water.build_kernel();
        water.write_output();
        water
    }

    pub fn count(&self) -> u32 {
        self.cols * self.rows
    }

    pub fn hex_size(&self) -> f32 {
        self.hex_size
    }

    pub fn span_x(&self) -> f32 {
        self.hex_size * 3.0_f32.sqrt() * (self.cols as f32 + 0.5)
    }

    pub fn span_z(&self) -> f32 {
        self.hex_size * 1.5 * self.rows as f32
    }

    /// Byte offset of the packed tile buffer inside Wasm memory.
    pub fn ptr(&self) -> u32 {
        self.output.as_ptr() as u32
    }

    /// Number of `f32` values in the packed tile buffer.
    pub fn len(&self) -> u32 {
        self.output.len() as u32
    }

    pub fn step(&mut self, dt: f32) {
        let frame = dt.clamp(0.0, 0.05);
        self.release_impulses(frame);
        let mut left = frame;
        while left > 0.0 {
            let step = left.min(1.0 / 120.0);
            self.integrate(step);
            left -= step;
        }
        self.hold_clicked(frame);
        self.write_output();
    }

    /// A drop hits world position `(x, z)`.
    /// The nearest tile drops immediately. Tiles inside `radius` follow after a short pause.
    pub fn drop_at(&mut self, x: f32, z: f32, radius: f32, speed: f32, weight: f32) {
        let radius = radius.max(self.hex_size * 4.0);
        let strength = speed.max(0.0) * weight.max(0.0);
        let hit = self.nearest(x, z);
        self.height[hit] = HIT_DEPTH;
        self.velocity[hit] = 0.0;
        self.held.push(HeldTile {
            index: hit as u32,
            time_left: HIT_DELAY,
        });

        let reach = radius * 2.1;
        let sigma = radius;
        let cols = self.cols as i32;
        let rows = self.rows as i32;
        for r in 0..rows {
            for q in 0..cols {
                let i = self.index(q, r);
                if i == hit {
                    continue;
                }
                let (hx, hz) = self.world(q, r);
                let dist = (hx - x).hypot(hz - z);
                if dist >= reach {
                    continue;
                }
                let falloff = (-(dist / sigma).powi(2)).exp();
                self.pending.push(DelayedImpulse {
                    index: i as u32,
                    impulse: strength * WAVE_IMPULSE_SCALE * falloff,
                    delay: HIT_DELAY + dist * DELAY_PER_DISTANCE,
                });
            }
        }
    }
}

impl Water {
    fn nearest(&self, x: f32, z: f32) -> usize {
        let mut best = 0;
        let mut best_dist = f32::MAX;
        let cols = self.cols as i32;
        let rows = self.rows as i32;
        for r in 0..rows {
            for q in 0..cols {
                let (hx, hz) = self.world(q, r);
                let dist = (hx - x).hypot(hz - z);
                if dist < best_dist {
                    best_dist = dist;
                    best = self.index(q, r);
                }
            }
        }
        best
    }

    fn hold_clicked(&mut self, dt: f32) {
        for hold in &mut self.held {
            hold.time_left -= dt;
            if hold.time_left <= 0.0 {
                continue;
            }
            let idx = hold.index as usize;
            self.height[idx] = HIT_DEPTH;
            self.velocity[idx] = 0.0;
        }
        self.held.retain(|hold| hold.time_left > 0.0);
    }

    fn release_impulses(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.pending.len() {
            self.pending[i].delay -= dt;
            if self.pending[i].delay > 0.0 {
                i += 1;
                continue;
            }
            let impulse = self.pending.swap_remove(i);
            let idx = impulse.index as usize;
            self.velocity[idx] -= impulse.impulse;
        }
    }

    fn index(&self, q: i32, r: i32) -> usize {
        (r as u32 * self.cols + q as u32) as usize
    }

    fn try_index(&self, q: i32, r: i32) -> Option<usize> {
        if q < 0 || r < 0 || q >= self.cols as i32 || r >= self.rows as i32 {
            None
        } else {
            Some(self.index(q, r))
        }
    }

    fn raw_world(q: i32, r: i32, size: f32) -> (f32, f32) {
        let x = size * 3.0_f32.sqrt() * (q as f32 + 0.5 * (r & 1) as f32);
        let z = size * 1.5 * r as f32;
        (x, z)
    }

    fn raw_center(&self) -> (f32, f32) {
        let (x0, z0) = Self::raw_world(0, 0, self.hex_size);
        let (x1, z1) = Self::raw_world(self.cols as i32 - 1, self.rows as i32 - 1, self.hex_size);
        ((x0 + x1) * 0.5, (z0 + z1) * 0.5)
    }

    fn world(&self, q: i32, r: i32) -> (f32, f32) {
        let (x, z) = Self::raw_world(q, r, self.hex_size);
        (x - self.origin_x, z - self.origin_z)
    }

    fn offset_to_axial(q: i32, r: i32) -> (i32, i32) {
        (q - (r - (r & 1)) / 2, r)
    }

    fn axial_to_offset(aq: i32, ar: i32) -> (i32, i32) {
        (aq + (ar - (ar & 1)) / 2, ar)
    }

    fn build_kernel(&mut self) {
        const DIRS: [(i32, i32); 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];
        let cols = self.cols as i32;
        let rows = self.rows as i32;
        let count = (cols * rows) as usize;
        self.kernel_index = Vec::with_capacity(count * KERNEL_LEN);
        self.kernel_weight = Vec::with_capacity(count * KERNEL_LEN);
        for r in 0..rows {
            for q in 0..cols {
                for radius in 1..=WAVE_REACH {
                    let falloff = (-(radius as f32 / WAVE_SIGMA).powi(2)).exp();
                    let (mut aq, mut ar) = Self::offset_to_axial(q, r);
                    aq += DIRS[4].0 * radius;
                    ar += DIRS[4].1 * radius;
                    for dir in DIRS {
                        for _ in 0..radius {
                            let (oq, orow) = Self::axial_to_offset(aq, ar);
                            let idx = match self.try_index(oq, orow) {
                                Some(i) => i as u32,
                                None => u32::MAX,
                            };
                            self.kernel_index.push(idx);
                            self.kernel_weight.push(falloff);
                            aq += dir.0;
                            ar += dir.1;
                        }
                    }
                }
            }
        }
    }

    fn wave_average(&self, cell: usize) -> f32 {
        let start = cell * KERNEL_LEN;
        let mut sum = 0.0;
        let mut weight = 0.0;
        for k in 0..KERNEL_LEN {
            let w = self.kernel_weight[start + k];
            weight += w;
            let j = self.kernel_index[start + k];
            if j != u32::MAX {
                sum += self.height[j as usize] * w;
            }
        }
        sum / weight
    }

    fn damping(&self, q: i32, r: i32) -> f32 {
        let inset_q = q.min(self.cols as i32 - 1 - q) as f32;
        let inset_r = r.min(self.rows as i32 - 1 - r) as f32;
        let inset = inset_q.min(inset_r);
        let dry = (1.0 - (inset / SPONGE).clamp(0.0, 1.0)).powi(2);
        DAMPING + EDGE_DAMPING * dry
    }

    fn integrate(&mut self, dt: f32) {
        let cols = self.cols as i32;
        let rows = self.rows as i32;
        for r in 0..rows {
            for q in 0..cols {
                let i = self.index(q, r);
                let average = self.wave_average(i);
                let h = self.height[i];
                let v = self.velocity[i];
                let accel = (average - h) * TENSION - h * RESTORE - v * self.damping(q, r);
                self.velocity[i] = v + accel * dt;
            }
        }
        for i in 0..self.height.len() {
            let v = self.velocity[i];
            let mut h = self.height[i] + v * dt;
            let mut next_v = v;
            if h < -1.2 {
                h = -1.2;
                next_v = next_v.max(0.0);
            } else if h > 1.2 {
                h = 1.2;
                next_v = next_v.min(0.0);
            }
            self.height[i] = h;
            self.velocity[i] = next_v;
        }
    }

    fn slopes(&self, q: i32, r: i32) -> (f32, f32) {
        let i = self.index(q, r);
        let h = self.height[i];
        let (x, z) = self.world(q, r);
        let Some(iq) = self.try_index(q + 1, r) else {
            return (0.0, 0.0);
        };
        let Some(ir) = self.try_index(q, r + 1) else {
            return (0.0, 0.0);
        };
        let (xq, zq) = self.world(q + 1, r);
        let (xr, zr) = self.world(q, r + 1);
        let dx1 = xq - x;
        let dz1 = zq - z;
        let dx2 = xr - x;
        let dz2 = zr - z;
        let det = dx1 * dz2 - dz1 * dx2;
        if det.abs() < 1.0e-6 {
            return (0.0, 0.0);
        }
        let dh1 = self.height[iq] - h;
        let dh2 = self.height[ir] - h;
        let gx = (dh1 * dz2 - dz1 * dh2) / det;
        let gz = (dx1 * dh2 - dh1 * dx2) / det;
        (gx, gz)
    }

    fn write_output(&mut self) {
        let cols = self.cols as i32;
        let rows = self.rows as i32;
        for r in 0..rows {
            for q in 0..cols {
                let i = self.index(q, r);
                let (x, z) = self.world(q, r);
                let (gx, gz) = self.slopes(q, r);
                let base = i * STRIDE;
                self.output[base] = x;
                self.output[base + 1] = z;
                self.output[base + 2] = self.height[i];
                self.output[base + 3] = gz.atan();
                self.output[base + 4] = -gx.atan();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn neighbors(row: i32) -> [(i32, i32); 6] {
        if row & 1 == 0 {
            [(1, 0), (0, -1), (-1, -1), (-1, 0), (-1, 1), (0, 1)]
        } else {
            [(1, 0), (1, -1), (0, -1), (-1, 0), (0, 1), (1, 1)]
        }
    }

    #[test]
    fn axial_roundtrip_hits_the_same_cell() {
        let water = Water::new(20, 16, 0.5);
        let (x, z) = water.world(7, 5);
        let mut best = 0;
        let mut best_dist = f32::MAX;
        for r in 0..water.rows as i32 {
            for q in 0..water.cols as i32 {
                let (hx, hz) = water.world(q, r);
                let dist = (hx - x).hypot(hz - z);
                if dist < best_dist {
                    best_dist = dist;
                    best = water.index(q, r);
                }
            }
        }
        assert_eq!(best, water.index(7, 5));
        assert!(best_dist < 1.0e-4);
    }

    #[test]
    fn impact_sinks_then_rebounds() {
        let mut water = Water::new(25, 25, 0.5);
        let q = 12;
        let r = 12;
        let (x, z) = water.world(q, r);
        water.drop_at(x, z, 1.4, 12.0, 2.0);
        let i = water.index(q, r);
        let mut min_h: f32 = 0.0;
        for _ in 0..40 {
            water.step(1.0 / 60.0);
            min_h = min_h.min(water.height[i]);
        }
        let mut max_after: f32 = min_h;
        for _ in 0..80 {
            water.step(1.0 / 60.0);
            max_after = max_after.max(water.height[i]);
        }
        assert!(min_h < -0.05, "surface should sink, min {min_h}");
        assert!(
            max_after > min_h + 0.05,
            "surface should rise after the hit, max {max_after} min {min_h}"
        );
    }

    #[test]
    fn ring_one_matches_offset_neighbors() {
        let water = Water::new(12, 10, 0.4);
        for r in 0..10 {
            for q in 0..12 {
                let mut expected = [0.0; 6];
                for (i, (dq, dr)) in neighbors(r).iter().enumerate() {
                    expected[i] = match water.try_index(q + dq, r + dr) {
                        Some(j) => j as f32,
                        None => -1.0,
                    };
                }
                let (mut aq, mut ar) = Water::offset_to_axial(q, r);
                aq += -1;
                ar += 1;
                let dirs = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];
                let mut got = [0.0; 6];
                for (i, dir) in dirs.iter().enumerate() {
                    let (oq, orow) = Water::axial_to_offset(aq, ar);
                    got[i] = match water.try_index(oq, orow) {
                        Some(j) => j as f32,
                        None => -1.0,
                    };
                    aq += dir.0;
                    ar += dir.1;
                }
                let mut got_sorted = got;
                let mut expected_sorted = expected;
                got_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                expected_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                assert_eq!(got_sorted, expected_sorted, "q {q} r {r}");
            }
        }
    }

    #[test]
    fn long_wave_crest_travels_many_tiles() {
        let mut water = Water::new(70, 50, 0.32);
        let q = 18;
        let r = 25;
        let (x, z) = water.world(q, r);
        water.drop_at(x, z, 3.2, 8.0, 2.0);
        let mut best_reach = 0;
        let mut best_crest = 0.0_f32;
        let mut min_h = 0.0_f32;
        for _ in 0..150 {
            water.step(1.0 / 60.0);
            for dq in 0..40 {
                let h = water.height[water.index(q + dq, r)];
                min_h = min_h.min(h);
                if h > 0.08 {
                    best_reach = best_reach.max(dq);
                    best_crest = best_crest.max(h);
                }
            }
        }
        assert!(min_h < -0.35, "drop should sink, min {min_h}");
        assert!(best_crest > 0.2, "wave should rise, crest {best_crest}");
        assert!(
            best_reach >= 20,
            "crest should travel across many tiles, reach {best_reach}"
        );
    }

    #[test]
    fn clicked_tile_drops_before_the_rest() {
        let mut water = Water::new(30, 24, 0.32);
        let q = 15;
        let r = 12;
        let (x, z) = water.world(q, r);
        water.drop_at(x, z, 3.2, 8.0, 2.0);
        let center = water.index(q, r);
        let mut far = center;
        let mut far_dist = 0.0_f32;
        for dq in 1..12 {
            let i = water.index(q + dq, r);
            let (hx, hz) = water.world(q + dq, r);
            let dist = (hx - x).hypot(hz - z);
            if (dist - 3.4).abs() < (far_dist - 3.4).abs() || far == center {
                far = i;
                far_dist = dist;
            }
        }
        water.step(1.0 / 60.0);
        water.step(1.0 / 60.0);
        assert!(
            water.height[center] < -0.08,
            "clicked tile should already be down, h {}",
            water.height[center]
        );
        assert!(
            water.height[far].abs() < 0.03,
            "tiles in the spot should still be waiting, h {} dist {far_dist}",
            water.height[far]
        );
        for _ in 0..45 {
            water.step(1.0 / 60.0);
        }
        assert!(
            water.height[far] < -0.02,
            "the spot should follow, h {}",
            water.height[far]
        );
    }
}
