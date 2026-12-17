// Wallpapr: aurora, drawn live at the screen's own size.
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

const vec3 NIGHT = vec3(0.016, 0.031, 0.102);
const vec3 NAVY = vec3(0.047, 0.110, 0.255);
const vec3 DUSK = vec3(0.090, 0.200, 0.360);
const vec3 GREEN = vec3(0.298, 0.949, 0.635);
const vec3 TEAL = vec3(0.150, 0.600, 0.680);
const vec3 MAGENTA = vec3(0.690, 0.369, 1.0);
const float LAKE = 0.80;

// Sharp-topped noise for mountain ridges.
float ridged(vec2 p) {
    float v = 0.5 * (1.0 - abs(noise(p) * 2.0 - 1.0));
    p = p * 2.1 + vec2(3.1, 1.7);
    v += 0.25 * (1.0 - abs(noise(p) * 2.0 - 1.0));
    p = p * 2.1 + vec2(7.3, 4.4);
    v += 0.125 * (1.0 - abs(noise(p) * 2.0 - 1.0));
    return v / 0.875;
}

// One curtain of light hanging from the sky: bright at its lower edge,
// fading upward into violet, in fine vertical rays.
// The fine vertical rays, shared by both curtains, shimmering slowly.
float rays_at(vec2 uv, float t) {
    vec2 shimmer = 1.5 * vec2(cos(t * 20.0 * H), sin(t * 20.0 * H));
    float r = fbm2(vec2(uv.x * 55.0, uv.y * 0.9) + shimmer);
    return r;
}

// One curtain of light hanging from the sky: bright at its lower edge,
// fading upward into violet. Its edge sways in slow waves.
vec3 curtain(vec2 uv, float t, float y0, float seed, float strength, float rays) {
    // Well below the lowest the curtain can hang, it adds nothing.
    if (uv.y > y0 + 0.17) {
        return vec3(0.0, 0.0, 0.0);
    }
    float x = uv.x;
    float edge = y0 + 0.09 * sin(x * 2.4 + seed + 0.6 * sin(t * 9.0 * H + seed))
        + 0.05 * sin(x * 5.3 + seed * 2.1 + t * 17.0 * H)
        + 0.025 * sin(x * 11.7 + seed * 3.3 - t * 23.0 * H);
    float up = edge - uv.y;
    float body = smoothstep(-0.006, 0.012, up) * exp(-max(up, 0.0) / 0.24);
    // The second curtain bends the shared rays smoothly into its own pattern.
    float r = mix(rays, 0.5 + 0.5 * sin(rays * 7.0 + seed), step(0.5, seed));
    r = 0.25 + 1.1 * r * r;
    vec3 c = mix(GREEN, TEAL, smoothstep(0.02, 0.14, up));
    c = mix(c, MAGENTA, smoothstep(0.10, 0.28, up) * 0.8);
    return c * body * r * strength;
}

float far_ridge(float x) {
    return 0.78 - 0.30 * pow(ridged(vec2(x * 2.2, 2.0)), 1.2);
}

float near_ridge(float x) {
    return 0.80 - 0.13 * pow(ridged(vec2(x * 3.4 + 11.0, 6.0)), 1.4);
}

vec3 above(vec2 uv, float t) {
    // Mountains first: inside one, the sky behind it is not worked out.
    // Above the highest peaks they are not worked out either.
    if (uv.y > 0.67) {
        float nr = near_ridge(uv.x);
        if (uv.y > nr) {
            return mix(vec3(0.035, 0.06, 0.13), vec3(0.02, 0.035, 0.08), smoothstep(nr, LAKE, uv.y));
        }
    }
    float fr = 1.0;
    if (uv.y > 0.48) {
        fr = far_ridge(uv.x);
    }
    if (uv.y > fr) {
        float shade = smoothstep(fr, LAKE, uv.y);
        vec3 m = mix(vec3(0.16, 0.24, 0.44), vec3(0.06, 0.10, 0.22), shade);
        // Snow and aurora light on the peaks.
        m = mix(m, vec3(0.72, 0.82, 0.95), smoothstep(0.012, 0.0, uv.y - fr) * smoothstep(0.62, 0.54, fr) * 0.7);
        return m + GREEN * 0.10 * exp(-(uv.y - fr) * 30.0);
    }
    vec3 col = mix(NIGHT, NAVY, smoothstep(0.0, 0.55, uv.y));
    col = mix(col, DUSK, smoothstep(0.5, LAKE, uv.y));
    vec2 cell = floor(uv * vec2(260.0, 146.0));
    vec2 inner = fract(uv * vec2(260.0, 146.0)) - 0.5;
    float star = step(0.99, hash(cell)) * smoothstep(0.25, 0.0, length(inner));
    col += vec3(0.9, 0.95, 1.0) * star * twinkle(cell, t) * 0.85;
    if (uv.y < 0.73) {
        float rays = rays_at(uv, t);
        col += curtain(uv, t, 0.56, 0.0, 1.0, rays) + curtain(uv, t, 0.44, 4.0, 0.6, rays);
    }
    return col;
}

void main() {
    vec2 uv = v_TexCoord;
    float t = g_Time;
    vec3 col;
    if (uv.y < LAKE) {
        col = above(uv, t);
    } else {
        // The lake mirrors the sky, rippled and darker.
        float depth = uv.y - LAKE;
        float ripple = 0.003 * sin(uv.y * 260.0 - t * 458.0 * H) * (0.4 + depth * 4.0);
        vec2 m = vec2(uv.x + ripple, LAKE - depth * 1.9);
        col = above(m, t) * 0.6 + vec3(0.008, 0.02, 0.05);
        col = mix(col, NIGHT, smoothstep(0.05, 0.25, depth) * 0.45);
        col += vec3(0.6, 0.75, 0.9) * 0.05 * smoothstep(0.004, 0.0, depth);
    }
    col *= 1.0 - 0.2 * pow(length((uv - 0.5) * vec2(1.2, 1.0)), 2.0);
    col += (hash(gl_FragCoord.xy) - 0.5) / 255.0;
    gl_FragColor = vec4(col, 1.0);
}
