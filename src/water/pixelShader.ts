// One fragment is one screen pixel.
// `pixels` is the half-float texture: x is height, y is horizontal speed.
// Height is up toward the camera. Speed is hypot(velocity_x, velocity_z).
// One top-down shader: bottom refraction, slope caustics, a tight sparkle, foam.

export const pixelVertexShader = /* glsl */ `
void main() {
    gl_Position = vec4(position.xy, 0.0, 1.0);
}
`

export const pixelFragmentShader = /* glsl */ `

uniform sampler2D pixels;
uniform float uTime;
uniform vec3 uLight;

out vec4 fragColor;

float tileTone(vec2 uv) {
    vec2 cell = floor(uv);
    vec2 grain = fract(uv);
    float grout = smoothstep(0.0, 0.16, grain.x) * smoothstep(1.0, 0.84, grain.x);
    grout *= smoothstep(0.0, 0.16, grain.y) * smoothstep(1.0, 0.84, grain.y);
    float tone = fract(sin(dot(cell, vec2(127.1, 311.7))) * 43758.5453);
    return grout * (0.45 + tone * 0.55);
}

float causticWeb(vec2 uv) {
    float bandA = sin(uv.x * 0.09 + sin(uv.y * 0.065));
    float bandB = sin(uv.y * 0.11 + cos(uv.x * 0.055));
    return pow(max(bandA * bandB, 0.0), 5.0);
}

float waveHash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void main() {
    ivec2 coord = ivec2(gl_FragCoord.xy);
    ivec2 size = textureSize(pixels, 0);

    ivec2 leftCoord  = clamp(coord + ivec2(-1, 0), ivec2(0), size - 1);
    ivec2 rightCoord = clamp(coord + ivec2( 1, 0), ivec2(0), size - 1);
    ivec2 upCoord    = clamp(coord + ivec2( 0, 1), ivec2(0), size - 1);
    ivec2 downCoord  = clamp(coord + ivec2( 0,-1), ivec2(0), size - 1);

    vec4 pixel = texelFetch(pixels, coord, 0);
    float height = pixel.x;
    float velocity = pixel.y;

    float left  = texelFetch(pixels, leftCoord, 0).x;
    float right = texelFetch(pixels, rightCoord, 0).x;
    float up    = texelFetch(pixels, upCoord, 0).x;
    float down  = texelFetch(pixels, downCoord, 0).x;

    float dx = (right - left) * 0.5;
    float dz = (up - down) * 0.5;
    float slope = length(vec2(dx, dz));

    // y смотрит в камеру. Взгляд сверху идёт вдоль y, не вдоль z.
    vec3 normal = normalize(vec3(-dx * 7.0, 1.0, -dz * 7.0));
    vec3 lightDir = normalize(uLight);
    vec3 viewDir = vec3(0.0, 1.0, 0.0);
    vec3 halfDir = normalize(lightDir + viewDir);

    float diffuse = max(dot(normal, lightDir), 0.0);
    float facing = max(dot(normal, viewDir), 0.0);
    float fresnel = pow(1.0 - facing, 3.0);

    // Дно видно сквозь воду. Наклон сдвигает точку, в которую смотрим.
    vec2 bottomUv = (vec2(coord) + vec2(uTime * 1.5, uTime * 0.7) + vec2(-dx, -dz) * 64.0) * 0.042;
    float tile = tileTone(bottomUv);
    vec3 groutColor = vec3(0.01, 0.1, 0.15);
    vec3 tileColor = vec3(0.025, 0.2, 0.26);
    vec3 bottomColor = mix(groutColor, tileColor, tile);

    float column = smoothstep(-0.55, 0.85, height);
    vec3 deepColor = vec3(0.006, 0.055, 0.12);
    vec3 shallowColor = vec3(0.03, 0.38, 0.42);
    vec3 waterColor = mix(bottomColor, deepColor, 0.62 + column * 0.28);
    waterColor = mix(waterColor, shallowColor, (1.0 - column) * 0.5);
    waterColor *= 0.72 + diffuse * 0.4;

    // Каустика во впадинах. Плывёт по времени и сдвигается наклоном волны.
    float curve = left + right + up + down - 4.0 * height;
    float focus = smoothstep(0.004, 0.03, curve);
    vec2 flow = vec2(dx, dz);
    vec2 causticUv = vec2(coord) + flow * 48.0 + vec2(uTime * 10.0, uTime * 7.0);
    vec2 tileCell = floor(causticUv * 0.06);
    float warpX = waveHash(tileCell);
    float warpY = waveHash(tileCell + vec2(19.1, 7.7));
    float caustic = causticWeb(causticUv + (vec2(warpX, warpY) - 0.5) * 22.0) * focus;
    waterColor += vec3(0.45, 0.95, 0.86) * caustic * 0.4;

    // Блик только на склоне, который повёрнут к свету.
    float spark = pow(max(dot(normal, halfDir), 0.0), 36.0) * diffuse;
    spark *= smoothstep(0.008, 0.045, slope);
    waterColor += vec3(0.2, 0.42, 0.44) * fresnel * diffuse * 0.4;
    waterColor += vec3(0.86, 0.98, 0.95) * spark * 1.5;

    float crest = smoothstep(0.04, 0.14, slope);
    float motion = smoothstep(0.03, 0.16, velocity);
    float foam = crest * motion;
    waterColor = mix(waterColor, vec3(0.62, 0.95, 0.9), foam * 0.7);

    fragColor = vec4(waterColor, 1.0);
}

`