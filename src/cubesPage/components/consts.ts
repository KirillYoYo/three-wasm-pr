import type { CubeData } from './types';

export const DESK_SIZE = 800;
export const CLICK_THRESHOLD = 5;

export const MAGNET_RANGE = 90;
export const ATTACH_EPS = 5;
export const LINK_STRENGTH = 0.6;

export const DRAG_ALPHA_START = 0.5;
export const DRAG_ALPHA_TARGET = 0.3;

export const EXPLODE_STRENGTH = -3000;
export const EXPLODE_ALPHA_DECAY = 0.1;
export const NORMAL_ALPHA_DECAY = 0.0228;

export const INITIAL_CUBES: CubeData[] = [
    { id: 'cube_1', x: 40, y: 80, size: 60, color: '#ef4444' },
    { id: 'cube_2', x: 120, y: 240, size: 60, color: '#22c55e' },
];

export const PALETTE = [
    '#ef4444', '#f97316', '#eab308', '#22c55e',
    '#06b6d4', '#3b82f6', '#8b5cf6', '#ec4899',
];