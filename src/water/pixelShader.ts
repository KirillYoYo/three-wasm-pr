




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


    vec4 pixel = texelFetch(pixels, coord, 0);

    float height = pixel.y;
    float velocity = pixel.w;


    float left  = texelFetch(pixels, coord + ivec2(-1, 0), 0).y;
    float right = texelFetch(pixels, coord + ivec2( 1, 0), 0).y;
    float up    = texelFetch(pixels, coord + ivec2( 0, 1), 0).y;
    float down  = texelFetch(pixels, coord + ivec2( 0,-1), 0).y;


    vec3 normal = normalize(vec3(
        left - right,
        2.0,
        down - up
    ));


    vec3 lightDir = normalize(vec3(-0.4, 0.8, 0.6));
    float diffuse = max(dot(normal, lightDir), 0.0);


    vec3 viewDir = vec3(0.0, 0.0, 1.0);
    vec3 halfDir = normalize(lightDir + viewDir);

    float specular = pow(
        max(dot(normal, halfDir), 0.0),
        96.0
    );


    float depth = clamp(height * 2.5 + 0.5, 0.0, 1.0);

    vec3 deepColor = vec3(0.015, 0.09, 0.16);
    vec3 shallowColor = vec3(0.025, 0.34, 0.39);

    vec3 waterColor = mix(deepColor, shallowColor, depth);


    waterColor *= 0.55 + diffuse * 0.65;


    waterColor += vec3(0.65, 0.85, 0.9) * specular;
    waterColor += vec3(0.02, 0.06, 0.08) * abs(velocity);

    fragColor = vec4(waterColor, 1.0);
}
`