// Wallpapr: silk, drawn live at the screen's own size.
uniform float g_Time;

varying vec2 v_TexCoord;

// x times itself (GLSL leaves pow of a negative number undefined).
float sq(float x) {
    return x * x;
}

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash(i);
    float b = hash(i + vec2(1.0, 0.0));
    float c = hash(i + vec2(0.0, 1.0));
    float d = hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

float fbm(vec2 p) {
    float v = 0.5 * noise(p);
    p = p * 2.03 + vec2(1.7, 9.2);
    v += 0.25 * noise(p);
    p = p * 2.01 + vec2(8.3, 2.8);
    v += 0.125 * noise(p);
    p = p * 2.02 + vec2(4.1, 7.4);
    v += 0.0625 * noise(p);
    return v / 0.9375;
}

// The same with three layers, and with two, for finer or fainter detail.
float fbm3(vec2 p) {
    float v = 0.5 * noise(p);
    p = p * 2.03 + vec2(1.7, 9.2);
    v += 0.25 * noise(p);
    p = p * 2.01 + vec2(8.3, 2.8);
    v += 0.125 * noise(p);
    return v / 0.875;
}

float fbm2(vec2 p) {
    float v = 0.5 * noise(p);
    p = p * 2.03 + vec2(1.7, 9.2);
    v += 0.25 * noise(p);
    return v / 0.75;
}

// One turn an hour. Every motion turns a whole number of times an hour,
// so Wallpapr's hourly time restart never shows.
const float H = 6.2831853 / 3600.0;

// A star in a grid cell twinkles at its own pace (2.4 to 6 seconds).
float twinkle(vec2 cell, float t) {
    float k = 600.0 + floor(hash(cell + vec2(7.1, 3.3)) * 900.0);
    return 0.55 + 0.45 * sin(t * k * H + hash(cell + vec2(2.9, 8.4)) * 40.0);
}

const vec3 DEEP = vec3(0.071, 0.055, 0.180);
const vec3 DUSK = vec3(0.173, 0.141, 0.408);
const vec3 PLUM = vec3(0.545, 0.243, 0.573);
const vec3 CORAL = vec3(0.906, 0.408, 0.482);
const vec3 APRICOT = vec3(1.0, 0.706, 0.424);
const vec3 CREAM = vec3(1.0, 0.945, 0.800);

// One ribbon: its centre line across the screen, its width, and how it
// twists. Returns the ribbon's colour in rgb and how much of it covers
// this pixel in a.
vec4 ribbon(vec2 p, float t, float y0, float amp, float freq, float phase, float width, vec3 c1, vec3 c2) {
    float centre = y0 + amp * sin(p.x * freq + phase + t * 29.0 * H) + 0.25 * amp * sin(p.x * freq * 2.3 + phase * 1.7 - t * 17.0 * H);
    float slope = amp * freq * cos(p.x * freq + phase + t * 29.0 * H);
    // The ribbon narrows where it turns, like cloth seen edge on.
    float s = sin(p.x * freq * 0.5 + phase * 0.7 + t * 11.0 * H);
    float twist = 0.35 + 0.65 * sqrt(s * s + 0.02);
    float w = width * twist;
    float d = (p.y - centre) / w;
    float cover = smoothstep(1.0, 0.85, abs(d));
    // Shade across the ribbon: lit along one side, shadowed along the other.
    float across = d * 0.5 + 0.5;
    vec3 c = mix(c1, c2, smoothstep(0.0, 1.0, across));
    float side = slope / (abs(slope) + 0.08);
    float sheen = pow(clamp(1.0 - abs(d - 0.35 * side), 0.0, 1.0), 6.0) * 0.6 * twist;
    c = mix(c, CREAM, clamp(sheen, 0.0, 1.0));
    c *= 0.65 + 0.35 * twist;
    return vec4(c, cover * 0.92);
}

void main() {
    vec2 uv = v_TexCoord;
    float t = g_Time;
    vec2 p = vec2(uv.x * 1.7778, uv.y);
    vec3 col = mix(DEEP, DUSK, smoothstep(0.0, 1.0, uv.y + 0.2 * uv.x));
    col += PLUM * 0.25 * exp(-length((uv - vec2(0.75, 0.3)) * vec2(1.4, 1.0)) * 2.5);
    vec4 r1 = ribbon(p, t, 0.40, 0.10, 2.2, 0.3, 0.085, DUSK, PLUM);
    col = mix(col, r1.rgb, r1.a);
    vec4 r2 = ribbon(p, t, 0.55, 0.12, 1.8, 2.1, 0.11, PLUM, CORAL);
    col = mix(col, r2.rgb, r2.a);
    vec4 r3 = ribbon(p, t, 0.68, 0.09, 2.6, 4.0, 0.07, CORAL, APRICOT);
    col = mix(col, r3.rgb, r3.a);
    // A soft glow where the light ribbons are.
    col += APRICOT * 0.10 * exp(-abs(uv.y - 0.62) * 6.0);
    col *= 1.0 - 0.3 * pow(length((uv - 0.5) * vec2(1.1, 1.0)), 2.0);
    col += (hash(gl_FragCoord.xy) - 0.5) / 255.0;
    gl_FragColor = vec4(col, 1.0);
}
