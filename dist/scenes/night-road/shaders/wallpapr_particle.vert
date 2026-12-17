// Wallpapr: sprite particles. Each corner arrives with the particle's
// centre, its corner, its turn and its width; the corner is placed here.
uniform mat4 g_ModelViewProjectionMatrix;

attribute vec3 a_Position;
attribute vec4 a_TexCoordVec4;
attribute vec4 a_Color;

varying vec2 v_TexCoord;
varying vec4 v_Color;

void main() {
    vec2 corner = a_TexCoordVec4.xy - vec2(0.5, 0.5);
    float c = cos(a_TexCoordVec4.z);
    float s = sin(a_TexCoordVec4.z);
    // Texture rows run down, scene y runs up.
    vec2 offset = vec2(corner.x * c + corner.y * s, corner.x * s - corner.y * c) * a_TexCoordVec4.w;
    gl_Position = mul(vec4(a_Position + vec3(offset, 0.0), 1.0), g_ModelViewProjectionMatrix);
    v_TexCoord = a_TexCoordVec4.xy;
    v_Color = a_Color;
}
