//! Физика мелкой воды. Здесь только формулы.
//! Сетка, соседи и запись пикселей живут в `pixels.rs`.
//! Чтобы поменять поведение, правь правую часть. Имена функций и аргументы оставь:
//! `pixels.rs` вызывает их именно так.
//!
//! Состояние ячейки: высота η и горизонтальная скорость на гранях.
//! Движение: ∂u/∂t = −g ∇η, плюс поверхностное натяжение.
//! Объём: ∂η/∂t = −∇·(d u). Поток через общую грань один на две ячейки,
//! поэтому вода не появляется и не исчезает сама. Стенка — нулевой поток.

/// Самый длинный шаг, секунды. Более длинный кадр обрезается.
const MAX_STEP: f32 = 1.0 / 20.0;

/// Сколько коротких шагов можно сделать за один кадр.
/// Дальше кадр всё равно обрезан до `MAX_STEP`, и запас уже покрывает его.
const MAX_SUBSTEPS: u32 = 16;

/// Запас к шагу, при котором схема ещё не разгоняет волну.
const CFL_SAFETY: f32 = 0.9;

/// `delta` приходит из кадра. Отрицательный шаг обнуляется, слишком большой обрезается.
#[inline]
pub fn step_delta(delta: f32) -> f32 {
    delta.clamp(0.0, MAX_STEP)
}

/// Самый длинный устойчивый подшаг.
/// `spacing` — шаг сетки, он же dx и dz. Скорость волны sqrt(g · глубина),
/// в двух измерениях её ещё умножает диагональ.
#[inline]
pub fn stable_delta(spacing: f32, gravity: f32, depth: f32, surface_tension: f32) -> f32 {
    let spacing = spacing.max(1.0);
    let gravity = gravity.max(0.0);
    let depth = depth.max(0.0);
    let tension = surface_tension.max(0.0);
    let wave_number = std::f32::consts::PI / spacing;
    let speed_sq = depth * (gravity + tension * wave_number * wave_number);
    let speed = speed_sq.sqrt();
    if speed < 1.0e-6 {
        return MAX_STEP;
    }
    CFL_SAFETY * spacing / (speed * std::f32::consts::SQRT_2)
}

/// Сколько одинаковых подшагов нужно, чтобы кадр `dt` остался устойчивым.
#[inline]
pub fn substep_count(
    spacing: f32,
    gravity: f32,
    depth: f32,
    surface_tension: f32,
    dt: f32,
) -> u32 {
    if !(dt.is_finite() && dt > 0.0) {
        return 1;
    }
    let stable = stable_delta(spacing, gravity, depth, surface_tension);
    if !stable.is_finite() || stable <= 0.0 {
        return 1;
    }
    let needed = (dt / stable).ceil();
    if !needed.is_finite() {
        return MAX_SUBSTEPS;
    }
    (needed as u32).clamp(1, MAX_SUBSTEPS)
}

/// Подшаги и длина одного подшага.
/// Если кадр длиннее, чем `MAX_SUBSTEPS` устойчивых шагов, лишнее время отбрасывается:
/// волна проходит меньше, но схема не разгоняется.
#[inline]
pub fn split_step(
    spacing: f32,
    gravity: f32,
    depth: f32,
    surface_tension: f32,
    dt: f32,
) -> (u32, f32) {
    let steps = substep_count(spacing, gravity, depth, surface_tension, dt);
    if !(dt.is_finite() && dt > 0.0) {
        return (steps, 0.0);
    }
    let stable = stable_delta(spacing, gravity, depth, surface_tension);
    if !stable.is_finite() || stable <= 0.0 {
        return (steps, dt);
    }
    let covered = stable * steps as f32;
    if covered.is_finite() && covered + 1.0e-6 < dt {
        return (steps, stable);
    }
    (steps, dt / steps as f32)
}

/// Ускорение потока, который смотрит из `here` в `ahead`.
/// Наклон высоты, умноженный на гравитацию, толкает воду к более низкой ячейке.
/// Поверхностное натяжение добавляет наклон кривизны: короткая волна бежит иначе.
/// Инерция сидит в самой скорости: ускорение только прибавляется к ней за `dt`.
#[inline(always)]
pub fn flow_acceleration(
    height_here: f32,
    height_ahead: f32,
    curvature_here: f32,
    curvature_ahead: f32,
    gravity: f32,
    surface_tension: f32,
    spacing: f32,
) -> f32 {
    let spacing = spacing.max(1.0);
    let gravity_accel =
        gravity_flow(height_here, height_ahead, gravity.max(0.0), spacing);
    let curvature_slope = (curvature_ahead - curvature_here) / spacing;
    gravity_accel + surface_tension.max(0.0) * curvature_slope
}

/// Ускорение только от наклона и гравитации, без поверхностного натяжения.
#[inline(always)]
pub fn gravity_flow(height_here: f32, height_ahead: f32, gravity: f32, spacing: f32) -> f32 {
    -gravity * (height_ahead - height_here) / spacing.max(1.0)
}

/// Множитель трения за шаг. Один на весь шаг: на каждой грани он только умножается.
#[inline]
pub fn flow_decay(damping: f32, dt: f32) -> f32 {
    (-damping.max(0.0) * dt).exp()
}

/// Новая скорость грани. `decay` — это `flow_decay`. Затухание гасит скорость и не трогает объём.
#[inline(always)]
pub fn next_flow(velocity: f32, acceleration: f32, decay: f32, dt: f32) -> f32 {
    (velocity + acceleration * dt) * decay
}

/// Новая высота из потоков через четыре грани.
/// `flow_right` и `flow_up` вытекают, `flow_left` и `flow_down` втекают.
/// `depth` — средняя глубина. Ноль глубины не переносит воду.
#[inline(always)]
pub fn next_height(
    height: f32,
    flow_left: f32,
    flow_right: f32,
    flow_down: f32,
    flow_up: f32,
    depth: f32,
    spacing: f32,
    dt: f32,
) -> f32 {
    let spacing = spacing.max(1.0);
    let divergence = (flow_right - flow_left + flow_up - flow_down) / spacing;
    height - depth.max(0.0) * divergence * dt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn higher_neighbor_pushes_flow_back() {
        let accel = flow_acceleration(0.0, 2.0, 0.0, 0.0, 10.0, 0.0, 2.0);
        assert!((accel + 10.0).abs() < 1.0e-5);
    }

    #[test]
    fn flat_water_does_not_accelerate() {
        let accel = flow_acceleration(1.0, 1.0, 3.0, 3.0, 9.81, 2.0, 1.0);
        assert!(accel.abs() < 1.0e-6);
    }

    #[test]
    fn two_cells_exchange_the_same_water() {
        let dt = 1.0 / 120.0;
        let depth = 4.0;
        let spacing = 2.0;
        let flow = 0.5;
        let left = next_height(1.0, 0.0, flow, 0.0, 0.0, depth, spacing, dt);
        let right = next_height(0.0, flow, 0.0, 0.0, 0.0, depth, spacing, dt);
        assert!((left + right - 1.0).abs() < 1.0e-6);
        assert!(left < 1.0);
        assert!(right > 0.0);
    }

    #[test]
    fn damping_slows_the_flow_only() {
        let flow = next_flow(2.0, 0.0, flow_decay(1.0, 1.0), 1.0);
        assert!((flow - 2.0 * (-1.0_f32).exp()).abs() < 1.0e-5);
    }

    #[test]
    fn long_frame_is_cut() {
        assert_eq!(step_delta(2.0), MAX_STEP);
        assert_eq!(step_delta(-1.0), 0.0);
    }

    #[test]
    fn finer_grid_deeper_water_and_stronger_gravity_need_more_steps() {
        let frame = 1.0 / 60.0;
        let coarse = substep_count(4.0, 9.81, 400.0, 0.0, frame);
        let fine = substep_count(1.0, 9.81, 400.0, 0.0, frame);
        let deeper = substep_count(1.0, 9.81, 1600.0, 0.0, frame);
        let heavier = substep_count(1.0, 40.0, 400.0, 0.0, frame);
        assert!(fine > coarse);
        assert!(deeper > fine);
        assert!(heavier > fine);
    }

    #[test]
    fn scheme_holds_across_depth_gravity_and_spacing() {
        for (spacing, gravity, depth) in [
            (1.0, 9.81, 10.0),
            (1.0, 9.81, 400.0),
            (1.0, 30.0, 200.0),
            (2.0, 20.0, 50.0),
            (4.0, 9.81, 400.0),
            (1.0, 9.81, 400.0),
        ] {
            bounded_channel(spacing, gravity, depth, 0.0);
        }
        bounded_channel(1.0, 9.81, 200.0, 40.0);
    }

    fn bounded_channel(spacing: f32, gravity: f32, depth: f32, tension: f32) {
        let n = 24;
        let mut height = vec![0.0_f32; n];
        let mut flow = vec![0.0_f32; n];
        height[n / 2] = 1.0;
        let frame = 1.0 / 60.0;
        let steps = substep_count(spacing, gravity, depth, tension, frame);
        let dt = frame / steps as f32;
        for _ in 0..90 {
            for _ in 0..steps {
                let mut curvature = vec![0.0_f32; n];
                if tension > 0.0 {
                    let scale = 1.0 / (spacing * spacing);
                    for i in 0..n {
                        let center = height[i];
                        let left = if i > 0 { height[i - 1] } else { center };
                        let right = if i + 1 < n { height[i + 1] } else { center };
                        curvature[i] = (left + right - 2.0 * center) * scale;
                    }
                }
                let mut next_flow_edge = vec![0.0_f32; n];
                for i in 0..n - 1 {
                    let accel = flow_acceleration(
                        height[i],
                        height[i + 1],
                        curvature[i],
                        curvature[i + 1],
                        gravity,
                        tension,
                        spacing,
                    );
                    next_flow_edge[i] = next_flow(flow[i], accel, flow_decay(0.2, dt), dt);
                }
                let mut next_height = vec![0.0_f32; n];
                for i in 0..n {
                    let left = if i > 0 { next_flow_edge[i - 1] } else { 0.0 };
                    next_height[i] =
                        next_height_from(height[i], left, next_flow_edge[i], depth, spacing, dt);
                }
                height = next_height;
                flow = next_flow_edge;
            }
        }
        let sum: f32 = height.iter().sum();
        assert!(
            (sum - 1.0).abs() < 1.0e-3,
            "spacing {spacing} gravity {gravity} depth {depth} sum {sum}"
        );
        assert!(
            height.iter().all(|value| value.is_finite() && value.abs() < 5.0),
            "spacing {spacing} gravity {gravity} depth {depth}"
        );
    }

    fn next_height_from(
        height: f32,
        flow_left: f32,
        flow_right: f32,
        depth: f32,
        spacing: f32,
        dt: f32,
    ) -> f32 {
        super::next_height(height, flow_left, flow_right, 0.0, 0.0, depth, spacing, dt)
    }
}
