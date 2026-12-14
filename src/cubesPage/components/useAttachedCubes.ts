import { useCallback, useRef, type RefObject } from 'react';
import type { Simulation, ForceLink } from 'd3-force';
import type { D3Node, LinkDatum, AttachedCube } from './types';
import { centerOf, dist, contactDist } from './helpers';
import { MAGNET_RANGE, ATTACH_EPS } from './consts';

type Params = {
    nodesRef: RefObject<D3Node[]>;
    simRef: RefObject<Simulation<D3Node, undefined> | null>;
    linkForceRef: RefObject<ForceLink<D3Node, LinkDatum> | null>;
    draggedIdRef: RefObject<string | null>;
};

export function useAttachedCubes({
                                     nodesRef,
                                     simRef,
                                     linkForceRef,
                                     draggedIdRef,
                                 }: Params) {
    const attachedRef = useRef<Map<string, AttachedCube>>(new Map());

    // притягивание кубов
    const updateMagnetLinks = useCallback(() => {
        const linkForce = linkForceRef.current;
        if (!linkForce) return;

        const draggedId = draggedIdRef.current;
        const dragged = draggedId
            ? nodesRef.current.find((n) => n.id === draggedId)
            : undefined;
        if (!dragged) {
            linkForce.links([]);
            return;
        }

        const { x: ax, y: ay } = centerOf(dragged);
        const links: LinkDatum[] = [];

        for (const n of nodesRef.current) {
            if (n.id === draggedId) continue;
            if (attachedRef.current.has(n.id)) continue;
            const { x: bx, y: by } = centerOf(n);
            if (dist(ax, ay, bx, by) < contactDist(n, dragged) + MAGNET_RANGE) {
                links.push({ source: dragged, target: n });
            }
        }
        linkForce.links(links);
    }, [nodesRef, linkForceRef, draggedIdRef]);

    // прилипание куба
    const tryAttach = useCallback((dragged: D3Node) => {
        const { x: ax, y: ay } = centerOf(dragged);
        for (const b of nodesRef.current) {
            if (b.id === dragged.id) continue;
            if (attachedRef.current.has(b.id)) continue;
            const { x: bx, y: by } = centerOf(b);
            if (dist(ax, ay, bx, by) <= contactDist(b, dragged) + ATTACH_EPS) {
                attachedRef.current.set(b.id, {
                    dx: bx - ax,
                    dy: by - ay,
                    size: b.size,
                });
            }
        }
    }, [nodesRef]);

    // убрать прилипший куб
    const excludeAttached = useCallback(() => {
        if (attachedRef.current.size === 0) return;
        const remaining = nodesRef.current.filter((n) => !attachedRef.current.has(n.id));
        if (remaining.length === nodesRef.current.length) return;
        nodesRef.current = remaining;
        simRef.current?.nodes(remaining);
    }, [nodesRef, simRef]);

    // вернуть прилипший куб (для "разьеденить")
    const restoreAttached = useCallback(() => {
        if (attachedRef.current.size === 0) return;
        const draggedId = draggedIdRef.current;
        const dragged = draggedId
            ? nodesRef.current.find((n) => n.id === draggedId)
            : undefined;
        if (!dragged) return;

        const { x: ax, y: ay } = centerOf(dragged);
        const extras: D3Node[] = [];
        for (const [id, off] of attachedRef.current) {
            extras.push({
                id,
                size: off.size,
                x: ax + off.dx,
                y: ay + off.dy,
                vx: 0,
                vy: 0,
            });
        }
        const newNodes = [...nodesRef.current, ...extras];
        nodesRef.current = newNodes;
        simRef.current?.nodes(newNodes);
    }, [nodesRef, simRef, draggedIdRef]);


    // выключить прилипание, включить физику d3
    const clearD3Locks = useCallback(() => {
        linkForceRef.current?.links([]);
        for (const n of nodesRef.current) {
            n.fx = null;
            n.fy = null;
        }
    }, [linkForceRef, nodesRef]);

    return {
        attachedRef,
        updateMagnetLinks,
        tryAttach,
        excludeAttached,
        restoreAttached,
        clearD3Locks,
    };
}