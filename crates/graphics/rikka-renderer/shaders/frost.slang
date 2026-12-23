import canvas.color;
import canvas.fx;
import canvas.oklab;

static const float3x3 BT2020_TO_BT709 = float3x3(
    1.6604910, -0.5876411, -0.0728499,
    -0.1245505, 1.1328999, -0.0083494,
    -0.0181508, -0.1005789, 1.1187297);

static const float3x3 BT709_TO_BT2020 = float3x3(
    0.6274039, 0.3292830, 0.0433131,
    0.0690973, 0.9195404, 0.0113623,
    0.0163914, 0.0880133, 0.8955953);

static const float EPSILON = 1.0e-6;

float cube_root(float value) {
    return pow(max(value, 0.0), 1.0 / 3.0);
}

float3 within_gamut(float3 color, float grey) {
    float low = min(color.r, min(color.g, color.b));
    float high = max(color.r, max(color.g, color.b));
    float kept = 1.0;
    if (low < 0.0) {
        kept = grey / max(grey - low, EPSILON);
    }
    if (high > 1.0) {
        kept = min(kept, (1.0 - grey) / max(high - grey, EPSILON));
    }
    return grey + (color - grey) * kept;
}

float folded(float lightness, float anchor, float room) {
    float away = abs(anchor - lightness);
    return abs(anchor - away * rsqrt(1.0 + away * away * (1.0 / (room * room) - 1.0)));
}

float3 frost(float3 light, float anchor, float room, float saturation) {
    float seen = cube_root(luminance(light));
    float lightness = folded(seen, anchor, room);
    float dimmed = min(lightness / max(seen, EPSILON), 1.0);
    float2 chroma = oklab_from_linear(light).yz * dimmed * saturation;
    float3 color = linear_from_oklab(float3(lightness, chroma));
    float grey = lightness * lightness * lightness;
    return within_gamut(color + (grey - luminance(color)), grey);
}

float noise(float2 position) {
    return frac(52.9829189 * frac(dot(position, float2(0.06711056, 0.00583715))));
}

[shader("fragment")]
float4 fragment([[vk::location(0)]] float2 v_uv : TEXCOORD0, float4 position : SV_Position)
    : SV_Target {
    float4 bounds = fx_clamp_bounds();
    float4 sampled = fx_sample_level(clamp(fx_src_uv(v_uv), bounds.xy, bounds.zw), 0.0);
    if (sampled.a <= 0.0) {
        return float4(0.0);
    }
    float4 params = fx.params[0];
    bool linear = params.w > 0.5;
    float3 seen = sampled.rgb / sampled.a;
    float3 light = linear
        ? clamp(mul(BT2020_TO_BT709, seen), float3(0.0), float3(1.0))
        : pow(clamp(seen, float3(0.0), float3(1.0)), float3(GAMMA22));
    float3 material = frost(light, params.x, params.y, params.z);
    if (linear) {
        return float4(mul(BT709_TO_BT2020, material) * sampled.a, sampled.a);
    }
    float2 shifted = position.xy + float2(5.588238, 5.588238);
    float3 encoded = pow(clamp(material, float3(0.0), float3(1.0)), float3(GAMMA22_INVERSE))
        + (noise(position.xy) - noise(shifted)) * (1.0 / 255.0);
    return float4(clamp(encoded, float3(0.0), float3(1.0)) * sampled.a, sampled.a);
}
