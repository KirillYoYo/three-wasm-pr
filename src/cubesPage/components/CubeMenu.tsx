import React from 'react';
import { PALETTE } from './consts';
import type { CubeData } from './types';
import './CubesDesk.css';

type Props = {
    cube: CubeData;
    onColorChange: (color: string) => void;
    onClose: () => void;
};

const CubeMenu: React.FC<Props> = ({ cube, onColorChange, onClose }) => (
    <div className="cube-menu">
        <div className="cube-menu__header">
            <div>
                Куб <code>{cube.id}</code>
            </div>
            <button
                type="button"
                className="cube-menu__close"
                onClick={onClose}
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
                        (c.toLowerCase() === cube.color.toLowerCase()
                            ? ' cube-menu__swatch--active'
                            : '')
                    }
                    style={{ backgroundColor: c }}
                    onClick={() => onColorChange(c)}
                    aria-label={`Цвет ${c}`}
                />
            ))}
        </div>

        <label className="cube-menu__custom">
            <span>Свой цвет</span>
            <input
                type="color"
                value={cube.color}
                onChange={(e) => onColorChange(e.target.value)}
            />
        </label>

        <div className="cube-menu__preview">
            <div
                className="cube-menu__preview-swatch"
                style={{ backgroundColor: cube.color }}
            />
            <code>{cube.color}</code>
        </div>
    </div>
);

export default CubeMenu;