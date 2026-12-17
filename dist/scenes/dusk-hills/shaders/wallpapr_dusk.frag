// Wallpapr: dusk, drawn live at the screen's own size.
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

// Colours of the sky from top to horizon.
const vec3 TOP = vec3(0.106, 0.086, 0.251);
const vec3 PLUM = vec3(0.420, 0.176, 0.435);
const vec3 CORAL = vec3(0.906, 0.408, 0.482);
const vec3 APRICOT = vec3(1.0, 0.706, 0.424);
const vec3 INK = vec3(0.118, 0.071, 0.200);
const vec2 SUN = vec2(0.64, 0.585);

vec3 sky(vec2 uv, float t) {
    float y = uv.y;
    vec3 c = mix(TOP, PLUM, smoothstep(0.0, 0.42, y));
    c = mix(c, CORAL, smoothstep(0.32, 0.60, y));
    c = mix(c, APRICOT, smoothstep(0.52, 0.70, y));
    float d = length((uv - SUN) * vec2(1.7778, 1.0));
    // The glow breathes slowly, every 10 seconds.
    float breathe = 1.0 + 0.14 * sin(t * 360.0 * H);
    c += vec3(1.0, 0.80, 0.55) * exp(-d * 7.0) * 0.45 * breathe;
    c += vec3(1.0, 0.90, 0.70) * exp(-d * 22.0) * 0.5 * breathe;
    c = mix(c, vec3(1.0, 0.96, 0.84), smoothstep(0.052, 0.046, d));
    // Faint stars high up, fading toward the glow.
    vec2 cell = floor(uv * vec2(220.0, 124.0));
    float h = hash(cell);
    vec2 inner = fract(uv * vec2(220.0, 124.0)) - 0.5;
    float star = step(0.992, h) * smoothstep(0.3, 0.0, length(inner));
    c += vec3(1.0, 0.95, 0.85) * star * twinkle(cell, t) * (1.0 - smoothstep(0.05, 0.38, y)) * 1.1;
    return c;
}

// The ridge of hill layer k (0 far to 4 near), as a height from the top.
float ridge(float x, float k) {
    float base = 0.62 + k * 0.07;
    float amp = 0.10 + k * 0.03;
    float freq = 1.3 + k * 0.8;
    float n = fbm3(vec2(x * freq + k * 13.7, k * 3.1));
    return base - amp * (n - 0.35) * 1.6;
}

void main() {
    vec2 uv = v_TexCoord;
    float t = g_Time;
    vec3 haze = mix(APRICOT, CORAL, 0.35);
    // Nearest hill first: the first one this pixel is inside is the one it
    // shows. Above a hill's highest possible ridge, it is not worked out.
    float layer = -1.0;
    float r = 0.0;
    for (float k = 4.0; k >= 0.0; k -= 1.0) {
        float highest = 0.62 + k * 0.07 - (0.10 + k * 0.03) * 1.04;
        if (layer < 0.0 && uv.y > highest) {
            float rk = ridge(uv.x, k);
            if (uv.y > rk) {
                layer = k;
                r = rk;
            }
        }
    }
    vec3 col;
    if (layer < 0.0) {
        col = sky(uv, t);
    } else {
        float near = layer / 4.0;
        col = mix(mix(haze, PLUM, 0.35), INK, pow(near, 0.8));
        // Light on the ridge facing the sun, mist pooling below it.
        float rim = exp(-(uv.y - r) * 90.0) * (1.0 - near) * 0.35;
        float mist = smoothstep(r, r + 0.18, uv.y) * (1.0 - near) * 0.35;
        col = mix(col, haze, mist) + vec3(1.0, 0.7, 0.5) * rim;
    }
    // Two bands of mist between the hills. They drift along a circle
    // through the noise, once a minute.
    vec2 drift = 1.2 * vec2(cos(t * 60.0 * H), sin(t * 60.0 * H));
    float band = 0.0;
    if (abs(uv.y - 0.70) < 0.16) {
        band = exp(-sq((uv.y - 0.70) / 0.06)) * smoothstep(0.35, 0.75, fbm3(vec2(uv.x * 2.6, 4.0) + drift)) * 0.6;
    }
    if (abs(uv.y - 0.80) < 0.13) {
        band = max(band, exp(-sq((uv.y - 0.80) / 0.05)) * smoothstep(0.4, 0.8, fbm3(vec2(uv.x * 2.0, 9.0) - drift)) * 0.45);
    }
    col = mix(col, haze, band);
    col *= 1.0 - 0.25 * pow(length((uv - 0.5) * vec2(1.2, 1.0)), 2.0);
    col += (hash(gl_FragCoord.xy) - 0.5) / 255.0;
    gl_FragColor = vec4(col, 1.0);
}
