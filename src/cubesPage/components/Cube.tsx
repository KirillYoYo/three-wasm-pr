import React, { type CSSProperties } from 'react';
import type { CubeData } from './types';
import './CubesDesk.css';

type Props = {
    cube: CubeData;
    dragging: boolean;
    selected: boolean;
    onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
};

const Cube: React.FC<Props> = ({ cube, dragging, selected, onPointerDown }) => {
    const style: CSSProperties = {
        left: cube.x,
        top: cube.y,
        width: cube.size,
        height: cube.size,
        backgroundColor: cube.color,
        zIndex: dragging ? 100 : selected ? 50 : 1,
    };

    return (
        <div
            className={`cube${dragging ? ' cube--dragging' : ''}`}
            data-selected={selected || undefined}
            style={style}
            onPointerDown={onPointerDown}
        />
    );
};

export default Cube;