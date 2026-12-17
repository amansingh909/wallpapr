// Wallpapr, Sunset sail: the boat rocking gently around its waterline and
// rising a little with the swell, every 6 seconds (a whole number of times
// an hour, so Wallpapr's hourly time restart does not show).
uniform sampler2D g_Texture0;
uniform float g_Time;

varying vec2 v_TexCoord;

void main() {
    vec2 size = vec2(278.0, 290.0);
    vec2 pivot = vec2(0.5, 0.883) * size;
    float phase = g_Time * 6.2831853 / 6.0;
    float angle = 0.03 * sin(phase);
    float lift = 1.5 * sin(phase + 1.2);
    // Where this pixel comes from in the still boat: turned back and lowered.
    vec2 p = v_TexCoord * size - pivot + vec2(0.0, lift);
    float c = cos(angle);
    float s = sin(angle);
    vec2 uv = (vec2(c * p.x + s * p.y, -s * p.x + c * p.y) + pivot) / size;
    float inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    gl_FragColor = texSample2D(g_Texture0, uv) * inside;
}
