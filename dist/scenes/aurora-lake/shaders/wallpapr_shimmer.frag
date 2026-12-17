// Wallpapr, Aurora lake: the painting, with the aurora (where the mask is
// light) slowly rippling sideways and a soft glow travelling through it.
uniform sampler2D g_Texture0;
uniform sampler2D g_Texture1;
uniform float g_Time;

varying vec2 v_TexCoord;

void main() {
    vec2 uv = v_TexCoord;
    float m = texSample2D(g_Texture1, uv).r;
    float t = g_Time;
    vec2 flow = vec2(
        sin(uv.y * 38.0 + t * 0.55 + 2.0 * sin(uv.x * 6.0 - t * 0.21)),
        sin(uv.x * 23.0 - t * 0.4)
    ) * vec2(0.0035, 0.0012) * m;
    vec3 col = texSample2D(g_Texture0, uv + flow).rgb;
    float wave = 0.5 + 0.5 * sin(uv.x * 11.0 - t * 0.35 + 1.7 * sin(uv.x * 3.0 + t * 0.13));
    col *= 1.0 + m * (0.24 * wave - 0.06);
    gl_FragColor = vec4(col, 1.0);
}
