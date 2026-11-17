//! Физика волны. Здесь только формулы.
//! Сетка, соседи и запись пикселей живут в `pixels.rs`.
//! Чтобы поменять поведение, правь правую часть. Имена функций и аргументы оставь:
//! `pixels.rs` вызывает их именно так.

/// Самый длинный шаг, секунды. Более длинный кадр обрезается.
const MAX_STEP: f32 = 1.0 / 20.0;

/// Сила из `click` умножается на это и становится ускорением участка на один шаг.
const HIT_GAIN: f32 = 40.0;

/// Ширина участка в пикселях, при которой тяга к соседям не масштабируется.
/// `GROUP = 16` — это участок 4×4. Более мелкий участок тянет сильнее,
/// чтобы волна за секунду проходила столько же пикселей.
const SPACING_REFERENCE: f32 = 4.0;

/// Участок такой ширины устойчив на одном шаге кадра.
/// `GROUP = 4` — это 2×2. Участок в 1 пиксель делает два коротких шага.
/// Число шагов не растёт, если кадр опоздал: иначе опоздание само себя усиливает.
const STABLE_SPACING: f32 = 2.0;

/// `delta` приходит из кадра. Отрицательный шаг обнуляется, слишком большой обрезается.
#[inline]
pub fn step_delta(delta: f32) -> f32 {
    delta.clamp(0.0, MAX_STEP)
}

/// Сколько коротких шагов нужно, чтобы мелкий участок не разлетался за один кадр.
#[inline]
pub fn substep_count(spacing: f32) -> u32 {
    let spacing = spacing.max(1.0);
    (STABLE_SPACING / spacing).ceil().max(1.0) as u32
}

/// Тяга по высоте. Положительная: соседи выше, точку тянет вверх.
/// `spacing` — ширина участка в пикселях. Соседей нет — тяги нет, волна уходит за край.
#[inline(always)]
pub fn height_pull(height: f32, neighbor_heights: &[f32], spacing: f32) -> f32 {
    if neighbor_heights.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    for neighbor in neighbor_heights {
        sum += *neighbor;
    }
    let average = sum / neighbor_heights.len() as f32;
    let spacing = spacing.max(1.0);
    let cells = SPACING_REFERENCE / spacing;
    (average - height) * cells * cells
}

/// Изгиб тяги относительно соседей. Его забирает дисперсия.
#[inline]
pub fn dispersion_pull(pull: f32, neighbor_pulls: &[f32], spacing: f32) -> f32 {
    height_pull(pull, neighbor_pulls, spacing)
}

/// Ускорение за шаг.
/// `height` тянет к нулю (гравитация). `pull` передаёт волну соседям.
/// `pull_spread` забирает дисперсия. `hit` — сила удара, уже одна на весь участок.
#[inline(always)]
pub fn acceleration(
    height: f32,
    pull: f32,
    pull_spread: f32,
    gravity: f32,
    elasticity: f32,
    dispersion: f32,
    hit: f32,
) -> f32 {
    -gravity * height + elasticity * pull - dispersion * pull_spread + hit * HIT_GAIN
}

/// Новая скорость. Инерция делит ускорение, затухание гасит скорость.
#[inline(always)]
pub fn next_velocity(
    velocity: f32,
    acceleration: f32,
    inertia: f32,
    damping: f32,
    dt: f32,
) -> f32 {
    let velocity = velocity + acceleration / inertia * dt;
    velocity * (-damping * dt).exp()
}

/// Новая высота из скорости.
#[inline(always)]
pub fn next_height(height: f32, velocity: f32, dt: f32) -> f32 {
    height + velocity * dt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn higher_neighbors_pull_up() {
        let pull = height_pull(0.0, &[1.0, 1.0, 1.0], SPACING_REFERENCE);
        assert!((pull - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn no_neighbors_means_no_pull() {
        assert_eq!(height_pull(2.0, &[], 1.0), 0.0);
        assert_eq!(dispersion_pull(2.0, &[], 1.0), 0.0);
    }

    #[test]
    fn finer_grid_pulls_harder_per_section() {
        let wide = height_pull(0.0, &[1.0], 4.0);
        let fine = height_pull(0.0, &[1.0], 1.0);
        assert!((fine / wide - 16.0).abs() < 1.0e-4);
    }

    #[test]
    fn long_frame_is_cut() {
        assert_eq!(step_delta(2.0), MAX_STEP);
        assert_eq!(step_delta(-1.0), 0.0);
    }

    #[test]
    fn group_four_keeps_one_step_per_frame() {
        assert_eq!(substep_count(2.0), 1);
    }

    #[test]
    fn one_pixel_sections_take_two_steps() {
        assert_eq!(substep_count(1.0), 2);
    }
}
