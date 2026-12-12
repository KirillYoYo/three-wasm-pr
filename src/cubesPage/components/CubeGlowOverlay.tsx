import React, { useEffect, useRef } from 'react';
import type { Emitter } from './types';

type Props = {
    width: number;
    height: number;
    getEmitters: () => Emitter[];
};

const MAX_EMITTERS = 4;

const VERT = `
attribute vec2 a_pos;
void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
`;

const FRAG = `
precision mediump float;

uniform vec2  u_res;
uniform float u_time;
uniform vec2  u_cubes[4];
uniform float u_sizes[4];
uniform float u_intensities[4];

void main() {
    vec2 p = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y);
    vec2 totalOffset = vec2(0.0);

    for (int i = 0; i < 4; i++) {
        if (u_intensities[i] <= 0.001) continue;

        vec2  delta = p - u_cubes[i];
        float d     = length(delta);
        float r     = u_sizes[i] * 0.5;
        float maxR  = 300.0;

        float disp = 0.0;
        for (int j = 0; j < 3; j++) {
            float fj    = float(j) + float(i) * 0.37;
            float phase = fract(u_time * 0.35 + fj * 0.3333);
            float crest = r + phase * maxR;
            float width = 15.0 + phase * 40.0;
            float ring  = exp(-pow((d - crest) / width, 2.0));
            float decay = 1.0 / (1.0 + phase * 2.5);
            disp += ring * decay;
        }
        disp *= smoothstep(r, r + 20.0, d);
        disp *= smoothstep(r + maxR, r + maxR * 0.6, d);
        disp *= u_intensities[i];

        vec2 dir = delta / max(d, 0.001);
        totalOffset += dir * disp * 25.0;
    }

    vec2 sampleP = p + totalOffset;

    vec2  g     = sampleP / 40.0;
    vec2  f     = fract(g);
    vec2  dcell = min(f, 1.0 - f);
    float lineX = 1.0 - smoothstep(0.0, 0.03, dcell.x);
    float lineY = 1.0 - smoothstep(0.0, 0.03, dcell.y);
    float line  = max(lineX, lineY);

    vec3 bg        = vec3(0.118, 0.227, 0.541);
    vec3 gridColor = vec3(1.0, 1.0, 1.0);
    vec3 col       = mix(bg, gridColor, line * 0.6);

    vec2  edge     = min(p, u_res - p);
    float edgeDist = min(edge.x, edge.y);
    col *= 0.7 + 0.3 * smoothstep(0.0, 60.0, edgeDist);

    gl_FragColor = vec4(col, 1.0);
}
`;

const CubeGlowOverlay: React.FC<Props> = ({ width, height, getEmitters }) => {
    const canvasRef = useRef<HTMLCanvasElement>(null);
    const getEmittersRef = useRef(getEmitters);

    useEffect(() => {
        getEmittersRef.current = getEmitters;
    }, [getEmitters]);

    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas) return;

        canvas.width = width;
        canvas.height = height;

        const gl = canvas.getContext('webgl', { alpha: true, antialias: true });
        if (!gl) return;

        const compile = (type: number, src: string) => {
            const sh = gl.createShader(type)!;
            gl.shaderSource(sh, src);
            gl.compileShader(sh);
            if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
                console.error('shader error:', gl.getShaderInfoLog(sh));
            }
            return sh;
        };

        const vs = compile(gl.VERTEX_SHADER, VERT);
        const fs = compile(gl.FRAGMENT_SHADER, FRAG);

        const prog = gl.createProgram()!;
        gl.attachShader(prog, vs);
        gl.attachShader(prog, fs);
        gl.linkProgram(prog);
        gl.useProgram(prog);

        const buf = gl.createBuffer();
        gl.bindBuffer(gl.ARRAY_BUFFER, buf);
        gl.bufferData(
            gl.ARRAY_BUFFER,
            new Float32Array([-1, -1, 3, -1, -1, 3]),
            gl.STATIC_DRAW,
        );

        const pos = gl.getAttribLocation(prog, 'a_pos');
        gl.enableVertexAttribArray(pos);
        gl.vertexAttribPointer(pos, 2, gl.FLOAT, false, 0, 0);

        const uRes  = gl.getUniformLocation(prog, 'u_res');
        const uTime = gl.getUniformLocation(prog, 'u_time');
        const uCubesLoc = gl.getUniformLocation(prog, 'u_cubes');
        const uSizesLoc = gl.getUniformLocation(prog, 'u_sizes');
        const uIntLoc   = gl.getUniformLocation(prog, 'u_intensities');

        gl.enable(gl.BLEND);
        gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
        gl.clearColor(0, 0, 0, 0);
        gl.uniform2f(uRes, width, height);

        let raf = 0;
        const start = performance.now();

        const render = () => {
            raf = requestAnimationFrame(render);

            gl.viewport(0, 0, width, height);
            gl.clear(gl.COLOR_BUFFER_BIT);

            gl.uniform1f(uTime, (performance.now() - start) / 1000);

            const emitters = getEmittersRef.current();

            const posArr: number[] = [];
            const sizeArr: number[] = [];
            const intArr: number[] = [];

            for (let i = 0; i < MAX_EMITTERS; i++) {
                const e = emitters[i];
                if (e) {
                    posArr.push(e.x, e.y);
                    sizeArr.push(e.size);
                    intArr.push(e.intensity);
                } else {
                    posArr.push(0, 0);
                    sizeArr.push(0);
                    intArr.push(0);
                }
            }

            gl.uniform2fv(uCubesLoc, posArr);
            gl.uniform1fv(uSizesLoc, sizeArr);
            gl.uniform1fv(uIntLoc, intArr);

            gl.drawArrays(gl.TRIANGLES, 0, 3);
        };

        render();

        return () => {
            cancelAnimationFrame(raf);
            gl.deleteProgram(prog);
            gl.deleteShader(vs);
            gl.deleteShader(fs);
            gl.deleteBuffer(buf);
        };
    }, [width, height]);

    return (
        <canvas
            ref={canvasRef}
            style={{
                position: 'absolute',
                inset: 0,
                width,
                height,
                pointerEvents: 'none',
                zIndex: 0,
            }}
        />
    );
};

export default CubeGlowOverlay;