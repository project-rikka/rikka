float3 oklab_from_linear(float3 c) {
    float l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    float m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    float s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
    float3 cone = pow(max(float3(l, m, s), float3(0.0)), float3(1.0 / 3.0));
    return float3(
        0.2104542553 * cone.x + 0.7936177850 * cone.y - 0.0040720468 * cone.z,
        1.9779984951 * cone.x - 2.4285922050 * cone.y + 0.4505937099 * cone.z,
        0.0259040371 * cone.x + 0.7827717662 * cone.y - 0.8086757660 * cone.z);
}

float3 linear_from_oklab(float3 lab) {
    float l = lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z;
    float m = lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z;
    float s = lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z;
    float3 cone = float3(l, m, s);
    cone = cone * cone * cone;
    return float3(
        4.0767416621 * cone.x - 3.3077115913 * cone.y + 0.2309699292 * cone.z,
        -1.2684380046 * cone.x + 2.6097574011 * cone.y - 0.3413193965 * cone.z,
        -0.0041960863 * cone.x - 0.7034186147 * cone.y + 1.7076147010 * cone.z);
}

float srgb_encode(float linear) {
    float c = clamp(linear, 0.0, 1.0);
    return c <= 0.0031308 ? 12.92 * c : 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

float3 srgb_encode(float3 linear) {
    return float3(srgb_encode(linear.r), srgb_encode(linear.g), srgb_encode(linear.b));
}
