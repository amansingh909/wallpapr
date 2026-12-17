// Wallpapr, Night road: a car's two tail lights driving away up the road,
// smaller as the road narrows. One trip takes 12 seconds, a whole number of
// times an hour, so Wallpapr's hourly time restart does not show.
uniform float g_Time;

varying vec2 v_TexCoord;

// Points along the road in frame pixels (x, y from the top) with the road's
// half width there, from the bottom of the frame to the horizon, closer
// together far away so the car seems to slow down.
const vec3 P0 = vec3(831.9, 1081.8, 130.70);
const vec3 P1 = vec3(945.1, 994.0, 98.02);
const vec3 P2 = vec3(1019.3, 912.2, 71.27);
const vec3 P3 = vec3(1042.0, 837.0, 50.09);
const vec3 P4 = vec3(1028.3, 769.0, 34.10);
const vec3 P5 = vec3(1001.4, 709.0, 22.84);
const vec3 P6 = vec3(977.9, 658.4, 15.80);
const vec3 P7 = vec3(964.5, 619.3, 12.33);
const vec3 P8 = vec3(960.0, 597.9, 11.52);

// Where the car is, a fraction u of the way along its trip.
vec3 along(float u) {
    float f = clamp(u, 0.0, 1.0) * 8.0;
    vec3 a = P0;
    a += (P1 - P0) * clamp(f - 0.0, 0.0, 1.0);
    a += (P2 - P1) * clamp(f - 1.0, 0.0, 1.0);
    a += (P3 - P2) * clamp(f - 2.0, 0.0, 1.0);
    a += (P4 - P3) * clamp(f - 3.0, 0.0, 1.0);
    a += (P5 - P4) * clamp(f - 4.0, 0.0, 1.0);
    a += (P6 - P5) * clamp(f - 5.0, 0.0, 1.0);
    a += (P7 - P6) * clamp(f - 6.0, 0.0, 1.0);
    a += (P8 - P7) * clamp(f - 7.0, 0.0, 1.0);
    return a;
}

// One light, on the left (side -1) or right (side 1) of the car.
vec4 light(vec2 p, vec3 at, float side) {
    vec2 c = vec2(at.x + side * 0.22 * at.z, at.y);
    float r = max(0.11 * at.z, 1.5);
    float d = length(p - c);
    float core = 1.0 - smoothstep(0.55 * r, r, d);
    float glow = exp(-(d * d) / (6.0 * r * r)) * 0.6;
    // Red with how much of it shows: a bright core and a soft glow.
    return vec4(mix(vec3(0.85, 0.12, 0.10), vec3(1.0, 0.55, 0.45), core), max(core, glow));
}

void main() {
    vec2 p = v_TexCoord * vec2(1920.0, 1080.0);
    float trip = fract(g_Time / 12.0);
    vec3 at = along(trip);
    float fade = smoothstep(0.0, 0.06, trip) * (1.0 - smoothstep(0.8, 1.0, trip));
    vec4 a = light(p, at, -1.0);
    vec4 b = light(p, at, 1.0);
    vec4 near = a.a > b.a ? a : b;
    gl_FragColor = vec4(near.rgb, near.a * fade);
}
