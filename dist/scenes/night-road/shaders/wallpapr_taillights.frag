// Wallpapr, Night road: a car's two tail lights driving away up the painted
// road, smaller as the road narrows, on an 11 second loop.
uniform float g_Time;

varying vec2 v_TexCoord;

// The road in the painting's own square coordinates (0 to 1).
float road_x(float t) {
    return 0.50 + 0.16 * sin(t * 5.5 + 0.4) * t;
}

float road_w(float t) {
    return 0.006 + 0.13 * pow(t, 1.6);
}

// Painting coordinates to frame pixels (the frame is a band of the square).
vec2 to_px(vec2 q) {
    return vec2(q.x * 1920.0, (q.y * 2048.0 - 591.0) * (1080.0 / 1152.0));
}

// One light, on the left (side -1) or right (side 1) of the road at t.
vec4 light(vec2 p, float t, float side) {
    float w = road_w(t);
    vec2 c = to_px(vec2(road_x(t) + side * 0.22 * w, 0.60 + 0.40 * t));
    float r = max(0.11 * w * 1920.0, 1.5);
    float d = length(p - c);
    float core = 1.0 - smoothstep(0.55 * r, r, d);
    float glow = exp(-(d * d) / (6.0 * r * r)) * 0.6;
    // Red with how much of it shows: a bright core and a soft glow.
    return vec4(mix(vec3(0.85, 0.12, 0.10), vec3(1.0, 0.55, 0.45), core), max(core, glow));
}

void main() {
    vec2 p = v_TexCoord * vec2(1920.0, 1080.0);
    float trip = fract(g_Time / 11.0);
    // From the bottom of the frame toward the horizon, slowing with distance.
    float t = 0.63 * pow(1.0 - trip, 1.5);
    float fade = smoothstep(0.0, 0.06, trip) * (1.0 - smoothstep(0.8, 1.0, trip));
    vec4 a = light(p, t, -1.0);
    vec4 b = light(p, t, 1.0);
    vec4 near = a.a > b.a ? a : b;
    gl_FragColor = vec4(near.rgb, near.a * fade);
}
