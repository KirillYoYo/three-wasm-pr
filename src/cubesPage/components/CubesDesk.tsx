import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
    forceSimulation,
    forceManyBody,
    forceCollide,
    forceLink,
    type Simulation,
    type ForceLink,
    type ForceManyBody,
} from 'd3-force';
import CubeGlowOverlay from './CubeGlowOverlay';
import CubeMenu from './CubeMenu';
import Cube from './Cube';
import { useAttachedCubes } from './useAttachedCubes';
import {
    DESK_SIZE,
    CLICK_THRESHOLD,
    LINK_STRENGTH,
    DRAG_ALPHA_START,
    DRAG_ALPHA_TARGET,
    EXPLODE_STRENGTH,
    EXPLODE_ALPHA_DECAY,
    NORMAL_ALPHA_DECAY,
    INITIAL_CUBES,
} from './consts';
import { clamp, centerOf, contactDist, forceBounds } from './helpers';
import type {
    CubeData,
    D3Node,
    LinkDatum,
    DragInfo,
    Emitter,
} from './types';
import './CubesDesk.css';

const CubesDesk: React.FC = () => {
    const [cubes, setCubes] = useState<CubeData[]>(INITIAL_CUBES);
    const [selectedId, setSelectedId] = useState<string | null>(null);
    const [dragId, setDragId] = useState<string | null>(null);
    const [exploding, setExploding] = useState(false);

    const deskRef = useRef<HTMLDivElement>(null);
    const dragInfoRef = useRef<DragInfo | null>(null);

    const nodesRef = useRef<D3Node[]>([]);
    const simRef = useRef<Simulation<D3Node, undefined> | null>(null);
    const linkForceRef = useRef<ForceLink<D3Node, LinkDatum> | null>(null);
    const chargeForceRef = useRef<ForceManyBody<D3Node> | null>(null);
    const explodingRef = useRef(false);
    const draggedIdRef = useRef<string | null>(null);
    const intensityRef = useRef(0);

    const {
        attachedRef,
        updateMagnetLinks,
        tryAttach,
        excludeAttached,
        restoreAttached,
        clearD3Locks,
    } = useAttachedCubes({ nodesRef, simRef, linkForceRef, draggedIdRef });

    const syncCubes = useCallback((dragged: D3Node | undefined) => {
        setCubes((prev) =>
            prev.map((c) => {
                const node = nodesRef.current.find((n) => n.id === c.id);
                if (node) {
                    const { x, y } = centerOf(node);
                    return { ...c, x: x - c.size / 2, y: y - c.size / 2 };
                }
                const off = attachedRef.current.get(c.id);
                if (off && dragged) {
                    const { x: ax, y: ay } = centerOf(dragged);
                    return {
                        ...c,
                        x: ax + off.dx - c.size / 2,
                        y: ay + off.dy - c.size / 2,
                    };
                }
                return c;
            }),
        );
    }, [attachedRef]);

    const beginDrag = useCallback((cube: CubeData, ev: React.PointerEvent) => {
        const node = nodesRef.current.find((n) => n.id === cube.id);
        if (!node) return;

        const { x, y } = centerOf(node);
        node.fx = x;
        node.fy = y;

        attachedRef.current.clear();
        draggedIdRef.current = cube.id;
        intensityRef.current = 0;

        // старт симуляции
        simRef.current
            ?.alpha(DRAG_ALPHA_START)
            .alphaTarget(DRAG_ALPHA_TARGET)
            .restart();

        dragInfoRef.current = {
            startClientX: ev.clientX,
            startClientY: ev.clientY,
            moved: false,
        };
        setDragId(cube.id);
    }, [attachedRef]);

    const moveDragged = useCallback(
        (node: D3Node, ev: PointerEvent, rect: DOMRect) => {
            const half = node.size / 2;
            node.fx = clamp(ev.clientX - rect.left, half, DESK_SIZE - half);
            node.fy = clamp(ev.clientY - rect.top, half, DESK_SIZE - half);
        },
        [],
    );

    const endDrag = useCallback(() => {
        restoreAttached();
        attachedRef.current.clear();
        draggedIdRef.current = null;
        clearD3Locks();
        simRef.current?.alphaTarget(0);
    }, [restoreAttached, attachedRef, clearD3Locks]);

    // init еффект
    useEffect(() => {
        const nodes: D3Node[] = INITIAL_CUBES.map((c) => ({
            id: c.id,
            size: c.size,
            x: c.x + c.size / 2,
            y: c.y + c.size / 2,
            vx: 0,
            vy: 0,
        }));
        nodesRef.current = nodes;

        const linkForce = forceLink<D3Node, LinkDatum>([])
            .id((d) => d.id)
            .distance((l) => contactDist(l.source as D3Node, l.target as D3Node))
            .strength(LINK_STRENGTH);

        const chargeForce = forceManyBody<D3Node>().strength(0);

        // ТИК TICK
        const sim = forceSimulation<D3Node>(nodes)
            .force('link', linkForce)
            .force('charge', chargeForce)
            .force('collide', forceCollide<D3Node>().radius((d) => d.size / 2 + 1).strength(1))
            .force('bounds', forceBounds(DESK_SIZE, DESK_SIZE))
            .velocityDecay(0.4)
            .alphaDecay(NORMAL_ALPHA_DECAY)
            .alphaTarget(0)
            .alpha(0)
            .stop()
            .on('tick', () => {
                const draggedId = draggedIdRef.current;
                const dragged = draggedId
                    ? nodesRef.current.find((n) => n.id === draggedId)
                    : undefined;

                if (dragged) {
                    tryAttach(dragged);
                    updateMagnetLinks();
                    excludeAttached();
                }

                syncCubes(dragged);
            })
            .on('end', () => {
                if (!explodingRef.current) return;
                explodingRef.current = false;
                chargeForceRef.current?.strength(0);
                sim.alphaDecay(NORMAL_ALPHA_DECAY);
                setExploding(false);
            });

        simRef.current = sim;
        linkForceRef.current = linkForce;
        chargeForceRef.current = chargeForce;

        return () => {
            sim.stop();
            simRef.current = null;
        };
    }, [tryAttach, updateMagnetLinks, excludeAttached, syncCubes]);

    // начало драга еффект
    useEffect(() => {
        if (!dragId) return;
        const info = dragInfoRef.current;
        const sim = simRef.current;
        const desk = deskRef.current;
        if (!info || !sim || !desk) return;

        const node = nodesRef.current.find((n) => n.id === dragId);
        if (!node) return;

        const handleMove = (ev: PointerEvent) => {
            const dx = ev.clientX - info.startClientX;
            const dy = ev.clientY - info.startClientY;
            if (!info.moved && Math.hypot(dx, dy) > CLICK_THRESHOLD) {
                info.moved = true;
            }
            moveDragged(node, ev, desk.getBoundingClientRect());
        };

        const handleUp = () => {
            endDrag();
            if (!info.moved) setSelectedId(dragId);
            setDragId(null);
            dragInfoRef.current = null;
        };

        window.addEventListener('pointermove', handleMove);
        window.addEventListener('pointerup', handleUp);
        window.addEventListener('pointercancel', handleUp);
        return () => {
            window.removeEventListener('pointermove', handleMove);
            window.removeEventListener('pointerup', handleUp);
            window.removeEventListener('pointercancel', handleUp);
        };
    }, [dragId, moveDragged, endDrag]);

    const handleCubePointerDown = useCallback(
        (e: React.PointerEvent<HTMLDivElement>, cube: CubeData) => {
            if (explodingRef.current) return;
            e.preventDefault();
            beginDrag(cube, e);
        },
        [beginDrag],
    );

    const handleDeskPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
        if (e.target === deskRef.current) setSelectedId(null);
    };

    // разлёт
    const handleDetach = useCallback(() => {
        if (explodingRef.current || cubes.length < 2 || dragId) return;
        const sim = simRef.current;
        const charge = chargeForceRef.current;
        if (!sim || !charge) return;

        restoreAttached();
        attachedRef.current.clear();
        draggedIdRef.current = null;
        clearD3Locks();

        const nodes = nodesRef.current;
        for (let i = 0; i < nodes.length; i++) {
            for (let j = i + 1; j < nodes.length; j++) {
                const dx = (nodes[i].x ?? 0) - (nodes[j].x ?? 0);
                const dy = (nodes[i].y ?? 0) - (nodes[j].y ?? 0);
                if (dx * dx + dy * dy < 1) {
                    nodes[i].x = (nodes[i].x ?? 0) + (Math.random() - 0.5) * 4;
                    nodes[i].y = (nodes[i].y ?? 0) + (Math.random() - 0.5) * 4;
                }
            }
        }

        explodingRef.current = true;
        setExploding(true);
        charge.strength(EXPLODE_STRENGTH);
        sim.alphaDecay(EXPLODE_ALPHA_DECAY).alpha(1).alphaTarget(0).restart();
    }, [cubes.length, dragId, restoreAttached, attachedRef, clearD3Locks]);

    const selectedCube = cubes.find((c) => c.id === selectedId);
    const setSelectedColor = (color: string) => {
        if (!selectedId) return;
        setCubes((prev) => prev.map((c) => (c.id === selectedId ? { ...c, color } : c)));
    };

    // данные для шейдера
    const getEmitters = useCallback((): Emitter[] => {
        if (explodingRef.current) {
            const alpha = simRef.current?.alpha() ?? 0;
            return nodesRef.current.map((n) => {
                const { x, y } = centerOf(n);
                return { x, y, size: n.size, intensity: alpha };
            });
        }

        const draggedId = draggedIdRef.current;
        if (draggedId) {
            const node = nodesRef.current.find((n) => n.id === draggedId);
            if (node) {
                intensityRef.current = Math.min(1, intensityRef.current + 0.12);
                const { x, y } = centerOf(node);
                return [{ x, y, size: node.size, intensity: intensityRef.current }];
            }
        }

        intensityRef.current = Math.max(0, intensityRef.current - 0.06);
        return [];
    }, []);

    return (
        <>
            <div ref={deskRef} className="cubes-desk" onPointerDown={handleDeskPointerDown}>
                <CubeGlowOverlay width={DESK_SIZE} height={DESK_SIZE} getEmitters={getEmitters} />
                {cubes.map((cube) => (
                    <Cube
                        key={cube.id}
                        cube={cube}
                        dragging={dragId === cube.id}
                        selected={selectedId === cube.id}
                        onPointerDown={(e) => handleCubePointerDown(e, cube)}
                    />
                ))}
            </div>

            <button
                type="button"
                className="cube-detach"
                onClick={handleDetach}
                disabled={exploding || cubes.length < 2 || !!dragId}
            >
                💥 Разъединить
            </button>

            {selectedCube && (
                <CubeMenu
                    cube={selectedCube}
                    onColorChange={setSelectedColor}
                    onClose={() => setSelectedId(null)}
                />
            )}
        </>
    );
};

export default CubesDesk;