// One fragment is one screen pixel.
// `pixels` is the Wasm buffer: each texel is x, y, z, velocity.
// y is the height, up toward the camera. z is the screen row; 0 is the bottom.
// Replace the body of main() when the water shader is ready.

export const pixelVertexShader = /* glsl */ `
void main() {
    gl_Position = vec4(position.xy, 0.0, 1.0);
}
`

export const pixelFragmentShader = /* glsl */ `
uniform sampler2D pixels;

out vec4 fragColor;

void main() {
    ivec2 coord = ivec2(gl_FragCoord.xy);

    // Текущее состояние точки
    vec4 pixel = texelFetch(pixels, coord, 0);

    float height = pixel.y;
    float velocity = pixel.w;

    // Соседние высоты
    float left  = texelFetch(pixels, coord + ivec2(-1, 0), 0).y;
    float right = texelFetch(pixels, coord + ivec2( 1, 0), 0).y;
    float up    = texelFetch(pixels, coord + ivec2( 0, 1), 0).y;
    float down  = texelFetch(pixels, coord + ivec2( 0,-1), 0).y;

    // Приближённая нормаль поверхности
    vec3 normal = normalize(vec3(
        left - right,
        2.0,
        down - up
    ));

    // Освещение
    vec3 lightDir = normalize(vec3(-0.4, 0.8, 0.6));
    float diffuse = max(dot(normal, lightDir), 0.0);

    // Отражение света
    vec3 viewDir = vec3(0.0, 0.0, 1.0);
    vec3 halfDir = normalize(lightDir + viewDir);

    float specular = pow(
        max(dot(normal, halfDir), 0.0),
        96.0
    );

    // Цвет воды в зависимости от высоты
    float depth = clamp(height * 2.5 + 0.5, 0.0, 1.0);

    vec3 deepColor = vec3(0.015, 0.09, 0.16);
    vec3 shallowColor = vec3(0.025, 0.34, 0.39);

    vec3 waterColor = mix(deepColor, shallowColor, depth);

    // Освещение поверхности
    waterColor *= 0.55 + diffuse * 0.65;

    // Блики и дополнительный акцент на движении
    waterColor += vec3(0.65, 0.85, 0.9) * specular;
    waterColor += vec3(0.02, 0.06, 0.08) * abs(velocity);

    fragColor = vec4(waterColor, 1.0);
}
`