static const float TAU = 6.28318530718;

uint3 pcg3d(uint3 v) {
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

float3 uniform3(uint3 seed) {
    return float3(pcg3d(seed) >> 8u) * (1.0 / 16777216.0);
}

float2 lattice_gradient(int2 cell) {
    float angle = float(pcg3d(uint3(uint2(cell), 0x2545f491u)).x >> 8u) * (TAU / 16777216.0);
    return float2(cos(angle), sin(angle));
}

float gradient_noise(float2 p) {
    float2 floored = floor(p);
    int2 cell = int2(floored);
    float2 f = p - floored;
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float a = dot(lattice_gradient(cell), f);
    float b = dot(lattice_gradient(cell + int2(1, 0)), f - float2(1.0, 0.0));
    float c = dot(lattice_gradient(cell + int2(0, 1)), f - float2(0.0, 1.0));
    float d = dot(lattice_gradient(cell + int2(1, 1)), f - float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float fbm(float2 p) {
    float sum = 0.0;
    float amplitude = 0.5;
    for (int octave = 0; octave < 4; octave++) {
        sum += amplitude * gradient_noise(p);
        p = float2(1.6 * p.x - 1.2 * p.y, 1.2 * p.x + 1.6 * p.y);
        amplitude *= 0.5;
    }
    return sum;
}
