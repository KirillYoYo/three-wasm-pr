import type { Force } from 'd3-force';
import type { D3Node } from './types';

export const clamp = (v: number, min: number, max: number) =>
    Math.max(min, Math.min(v, max));

export const centerOf = (n: D3Node) => ({
    x: n.fx ?? n.x ?? 0,
    y: n.fy ?? n.y ?? 0,
});

export const dist = (ax: number, ay: number, bx: number, by: number) =>
    Math.hypot(bx - ax, by - ay);

export const contactDist = (a: { size: number }, b: { size: number }) =>
    (a.size + b.size) / 2;

export function forceBounds(width: number, height: number): Force<D3Node, undefined> {
    let nodes: D3Node[] = [];
    const force = () => {
        for (const n of nodes) {
            const r = n.size / 2;
            const x = n.x ?? 0;
            const y = n.y ?? 0;
            if (x - r < 0) { n.x = r; n.vx = Math.abs(n.vx ?? 0) * 0.4; }
            else if (x + r > width) { n.x = width - r; n.vx = -Math.abs(n.vx ?? 0) * 0.4; }
            if (y - r < 0) { n.y = r; n.vy = Math.abs(n.vy ?? 0) * 0.4; }
            else if (y + r > height) { n.y = height - r; n.vy = -Math.abs(n.vy ?? 0) * 0.4; }
        }
    };
    force.initialize = (n: D3Node[]) => { nodes = n; };
    return force as Force<D3Node, undefined>;
}