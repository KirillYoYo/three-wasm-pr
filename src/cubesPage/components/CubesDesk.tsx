import React, {useCallback, useEffect, useRef, useState, type CSSProperties} from 'react';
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
import {
    DESK_SIZE,
    CLICK_THRESHOLD,
    MAGNET_RANGE,
    ATTACH_EPS,
    LINK_STRENGTH,
    DRAG_ALPHA_START,
    DRAG_ALPHA_TARGET,
    EXPLODE_STRENGTH,
    EXPLODE_ALPHA_DECAY,
    NORMAL_ALPHA_DECAY,
    INITIAL_CUBES,
    PALETTE,
} from './consts';
import {
    clamp,
    centerOf,
    dist,
    contactDist,
    forceBounds,
} from './helpers';
import type {
    CubeData,
    D3Node,
    LinkDatum,
    AttachedCube,
    DragInfo, Emitter,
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

    const attachedRef = useRef<Map<string, AttachedCube>>(new Map());
    const draggedIdRef = useRef<string | null>(null);
    const intensityRef = useRef(0);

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

        const {x: ax, y: ay} = centerOf(dragged);
        const links: LinkDatum[] = [];

        for (const n of nodesRef.current) {
            if (n.id === draggedId) continue;
            if (attachedRef.current.has(n.id)) continue;
            const {x: bx, y: by} = centerOf(n);
            if (dist(ax, ay, bx, by) < contactDist(n, dragged) + MAGNET_RANGE) {
                links.push({source: dragged, target: n});
            }
        }
        linkForce.links(links);
    }, []);


    // прилипание куба
    const tryAttach = useCallback((dragged: D3Node) => {
        const {x: ax, y: ay} = centerOf(dragged);
        for (const b of nodesRef.current) {
            if (b.id === dragged.id) continue;
            if (attachedRef.current.has(b.id)) continue;
            const {x: bx, y: by} = centerOf(b);
            if (dist(ax, ay, bx, by) <= contactDist(b, dragged) + ATTACH_EPS) {
                attachedRef.current.set(b.id, {
                    dx: bx - ax,
                    dy: by - ay,
                    size: b.size,
                });
            }
        }
    }, []);

    // убрать прилипший куб
    const excludeAttached = useCallback(() => {
        if (attachedRef.current.size === 0) return;
        const remaining = nodesRef.current.filter((n) => !attachedRef.current.has(n.id));
        if (remaining.length === nodesRef.current.length) return;
        nodesRef.current = remaining;
        simRef.current?.nodes(remaining);
    }, []);

    // вернуть прилипший куб (для "разьеденить")
    const restoreAttached = useCallback(() => {
        if (attachedRef.current.size === 0) return;
        const draggedId = draggedIdRef.current;
        const dragged = draggedId
            ? nodesRef.current.find((n) => n.id === draggedId)
            : undefined;
        if (!dragged) return;

        const {x: ax, y: ay} = centerOf(dragged);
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
    }, []);

    const syncCubes = useCallback((dragged: D3Node | undefined) => {
        setCubes((prev) =>
            prev.map((c) => {
                const node = nodesRef.current.find((n) => n.id === c.id);
                if (node) {
                    const {x, y} = centerOf(node);
                    return {...c, x: x - c.size / 2, y: y - c.size / 2};
                }
                const off = attachedRef.current.get(c.id);
                if (off && dragged) {
                    const {x: ax, y: ay} = centerOf(dragged);
                    return {
                        ...c,
                        x: ax + off.dx - c.size / 2,
                        y: ay + off.dy - c.size / 2,
                    };
                }
                return c;
            }),
        );
    }, []);

    // выключить прилипание, включить физику d3
    const clearD3Locks = useCallback(() => {
        linkForceRef.current?.links([]);
        for (const n of nodesRef.current) {
            n.fx = null;
            n.fy = null;
        }
    }, []);

    const beginDrag = useCallback((cube: CubeData, ev: React.PointerEvent) => {
        const node = nodesRef.current.find((n) => n.id === cube.id);
        if (!node) return;

        const {x, y} = centerOf(node);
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
    }, []);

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
    }, [restoreAttached, clearD3Locks]);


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

    // начало драга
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
    }, [cubes.length, dragId, restoreAttached, clearD3Locks]);

    const selectedCube = cubes.find((c) => c.id === selectedId);
    const setSelectedColor = (color: string) => {
        if (!selectedId) return;
        setCubes((prev) => prev.map((c) => (c.id === selectedId ? {...c, color} : c)));
    };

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
                <CubeGlowOverlay width={DESK_SIZE} height={DESK_SIZE} getEmitters={getEmitters}/>
                {cubes.map((cube) => {
                    const isDragging = dragId === cube.id;
                    const isSelected = selectedId === cube.id;
                    const style: CSSProperties = {
                        left: cube.x,
                        top: cube.y,
                        width: cube.size,
                        height: cube.size,
                        backgroundColor: cube.color,
                        zIndex: isDragging ? 100 : isSelected ? 50 : 1,
                    };
                    return (
                        <div
                            key={cube.id}
                            className={`cube${isDragging ? ' cube--dragging' : ''}`}
                            data-selected={isSelected || undefined}
                            style={style}
                            onPointerDown={(e) => handleCubePointerDown(e, cube)}
                        />
                    );
                })}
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
                <div className="cube-menu">
                    <div className="cube-menu__header">
                        <div>
                            Куб <code>{selectedCube.id}</code>
                        </div>
                        <button
                            type="button"
                            className="cube-menu__close"
                            onClick={() => setSelectedId(null)}
                            aria-label="Закрыть"
                        >
                            ×
                        </button>
                    </div>

                    <div className="cube-menu__section">Цвет</div>

                    <div className="cube-menu__palette">
                        {PALETTE.map((c) => (
                            <button
                                key={c}
                                type="button"
                                className={
                                    'cube-menu__swatch' +
                                    (c.toLowerCase() === selectedCube.color.toLowerCase()
                                        ? ' cube-menu__swatch--active'
                                        : '')
                                }
                                style={{backgroundColor: c}}
                                onClick={() => setSelectedColor(c)}
                                aria-label={`Цвет ${c}`}
                            />
                        ))}
                    </div>

                    <label className="cube-menu__custom">
                        <span>Свой цвет</span>
                        <input
                            type="color"
                            value={selectedCube.color}
                            onChange={(e) => setSelectedColor(e.target.value)}
                        />
                    </label>

                    <div className="cube-menu__preview">
                        <div
                            className="cube-menu__preview-swatch"
                            style={{backgroundColor: selectedCube.color}}
                        />
                        <code>{selectedCube.color}</code>
                    </div>
                </div>
            )}
        </>
    );
};

export default CubesDesk;