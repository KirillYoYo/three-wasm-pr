import type { SimulationNodeDatum, SimulationLinkDatum } from 'd3-force';

export type CubeData = {
    id: string;
    x: number;
    y: number;
    size: number;
    color: string;
};

export type D3Node = SimulationNodeDatum & {
    id: string;
    size: number;
};

export type LinkDatum = SimulationLinkDatum<D3Node>;

export type AttachedCube = {
    dx: number;
    dy: number;
    size: number;
};

export type DragInfo = {
    startClientX: number;
    startClientY: number;
    moved: boolean;
};

export type DraggedCube = {
    x: number;
    y: number;
    size: number;
    intensity: number;
} | null;

export type Emitter = {
    x: number;
    y: number;
    size: number;
    intensity: number;
};