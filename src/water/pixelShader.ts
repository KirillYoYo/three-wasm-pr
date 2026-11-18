// One fragment is one screen pixel.
// `pixels` is the Wasm buffer: each texel is x, y, z, horizontal speed.
// y is the height, up toward the camera. z is the screen row; 0 is the bottom.
// The fourth component is hypot(velocity_x, velocity_z).
// Replace the body of main() when the water shader is ready.

export const pixelVertexShader = /* glsl */ `
void main() {
    gl_Position = vec4(position.xy, 0.0, 1.0);
}
`

export const pixelFragmentShader = /* glsl */ `

uniform sampler2D pixels;
uniform float uTime;

out vec4 fragColor;

void main() {
    ivec2 coord = ivec2(gl_FragCoord.xy);
    ivec2 size = textureSize(pixels, 0);

    // Защита от выхода за границы текстуры
    ivec2 leftCoord  = clamp(coord + ivec2(-1, 0), ivec2(0), size - 1);
    ivec2 rightCoord = clamp(coord + ivec2( 1, 0), ivec2(0), size - 1);
    ivec2 upCoord    = clamp(coord + ivec2( 0, 1), ivec2(0), size - 1);
    ivec2 downCoord  = clamp(coord + ivec2( 0,-1), ivec2(0), size - 1);

    // Данные физики
    vec4 pixel = texelFetch(pixels, coord, 0);

    float height = pixel.y;
    float velocity = pixel.w;

    float left  = texelFetch(pixels, leftCoord, 0).y;
    float right = texelFetch(pixels, rightCoord, 0).y;
    float up    = texelFetch(pixels, upCoord, 0).y;
    float down  = texelFetch(pixels, downCoord, 0).y;

    // Градиент поверхности
    float dx = (right - left) * 0.5;
    float dz = (up - down) * 0.5;

    float slope = length(vec2(dx, dz));

    // Нормаль поверхности
    vec3 normal = normalize(vec3(
        -dx * 7.0,
        1.0,
        -dz * 7.0
    ));

    // Освещение
    vec3 lightDir = normalize(vec3(-0.4, 0.8, 0.6));
    vec3 viewDir = normalize(vec3(0.0, 0.0, 1.0));

    float diffuse = max(dot(normal, lightDir), 0.0);

    // Fresnel
    float fresnel = pow(
        1.0 - max(dot(normal, viewDir), 0.0),
        2.5
    );

    // Цветовая палитра
    vec3 deepColor = vec3(0.008, 0.075, 0.16);
    vec3 middleColor = vec3(0.015, 0.30, 0.39);
    vec3 brightColor = vec3(0.04, 0.66, 0.65);

    // Высота влияет на оттенок
    float heightTone = smoothstep(-0.12, 0.18, height);

    vec3 waterColor = mix(
        deepColor,
        middleColor,
        heightTone
    );

    waterColor = mix(
        waterColor,
        brightColor,
        smoothstep(0.65, 1.0, heightTone) * 0.45
    );

    // Основное освещение
    waterColor *= 0.65 + diffuse * 0.55;

    // Широкие стилизованные блики
    vec3 halfDir = normalize(lightDir + viewDir);

    float specular = pow(
        max(dot(normal, halfDir), 0.0),
        24.0
    );

    float softSpecular = pow(
        max(dot(normal, halfDir), 0.0),
        7.0
    );

    waterColor += vec3(0.35, 0.9, 0.88) * specular * 0.65;
    waterColor += vec3(0.08, 0.4, 0.43) * softSpecular * 0.35;

    // Fresnel-подсветка
    waterColor += vec3(0.03, 0.32, 0.38) * fresnel * 0.5;

    // Процедурная каустика
    vec2 p = vec2(coord);

    float causticA = sin(
        p.x * 0.035 +
        sin(p.y * 0.025 + uTime * 0.7) * 1.8 +
        uTime * 0.4
    );

    float causticB = sin(
        p.y * 0.045 -
        p.x * 0.018 -
        uTime * 0.55
    );

    float caustic = pow(
        max(causticA * causticB, 0.0),
        5.0
    );

    waterColor += vec3(0.12, 0.65, 0.62) * caustic * 0.35;

    // Светлые акценты на движущихся гребнях
    float crest = smoothstep(0.035, 0.12, slope);
    float motion = smoothstep(0.02, 0.12, velocity);

    float foam = crest * motion;

    waterColor = mix(
        waterColor,
        vec3(0.35, 0.95, 0.88),
        foam * 0.65
    );

    fragColor = vec4(waterColor, 1.0);
}

`