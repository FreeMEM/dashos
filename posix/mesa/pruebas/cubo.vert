#version 450
// SPDX-License-Identifier: MPL-2.0
// Un cubo sin búfer de vértices: seis caras de dos triángulos, sacadas del número de vértice.
layout(push_constant) uniform Datos { mat4 mvp; mat4 giro; } d;
layout(location = 0) out vec3 color;
const vec3 ejes[3] = vec3[](vec3(1, 0, 0), vec3(0, 1, 0), vec3(0, 0, 1));
const vec2 esquinas[6] = vec2[](vec2(-1, -1), vec2(1, -1), vec2(1, 1), vec2(-1, -1), vec2(1, 1), vec2(-1, 1));
const vec3 colores[6] = vec3[](vec3(0.96, 0.42, 0.18), vec3(0.20, 0.55, 0.95), vec3(0.98, 0.82, 0.25),
                               vec3(0.35, 0.80, 0.45), vec3(0.85, 0.30, 0.60), vec3(0.45, 0.85, 0.90));
void main() {
    int cara = gl_VertexIndex / 6;
    int eje = cara / 2;
    float lado = cara % 2 == 0 ? 1.0 : -1.0;
    vec2 e = esquinas[gl_VertexIndex % 6];
    vec3 normal = ejes[eje] * lado;
    vec3 p = normal + ejes[(eje + 1) % 3] * e.x + ejes[(eje + 2) % 3] * e.y;
    gl_Position = d.mvp * vec4(p, 1.0);
    float luz = max(dot(mat3(d.giro) * normal, normalize(vec3(0.4, 0.8, 0.6))), 0.0);
    color = colores[cara] * (0.35 + 0.65 * luz);
}
