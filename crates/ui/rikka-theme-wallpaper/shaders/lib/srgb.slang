float srgb_encode(float linear) {
    float c = clamp(linear, 0.0, 1.0);
    return c <= 0.0031308 ? 12.92 * c : 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

float3 srgb_encode(float3 linear) {
    return float3(srgb_encode(linear.r), srgb_encode(linear.g), srgb_encode(linear.b));
}
