static const float CORNER_REACH = 1.6;
static const float ARC_INSET = 0.29289322;
static const float FREE_EXPONENT = 3.42823956;

struct Border {
    float distance;
    float2 normal;
}

Border border_within(float2 p, float2 half_size, float4 radii, float limit) {
    float r = min((p.x > 0.0) ? ((p.y > 0.0) ? radii.z : radii.y)
                              : ((p.y > 0.0) ? radii.w : radii.x),
                  limit);
    float2 facing = select(p < float2(0.0), float2(-1.0), float2(1.0));
    float reach = (r > 0.0) ? min(r * CORNER_REACH, limit) : 0.0;
    float2 d = abs(p) - half_size + reach;
    if (min(d.x, d.y) <= 0.0) {
        float2 axis = (d.x >= d.y) ? float2(facing.x, 0.0) : float2(0.0, facing.y);
        return { max(d.x, d.y) - reach, axis };
    }
    if (r <= 0.0 || r >= limit) {
        float apart = length(d);
        return { apart - reach, facing * d / apart };
    }
    float n = (reach < r * CORNER_REACH)
        ? -0.69314718 / log(1.0 - ARC_INSET * r / reach)
        : FREE_EXPONENT;
    float2 m = d / reach;
    float2 powered = pow(m, float2(n));
    float sum = powered.x + powered.y;
    float norm = pow(sum, 1.0 / n);
    float2 slope = (powered / m) * (norm / sum);
    float steepness = length(slope);
    return { (norm - 1.0) * reach / steepness, facing * slope / steepness };
}

float sd_rounded_rect(float2 p, float2 half_size, float4 radii) {
    return border_within(p, half_size, radii, min(half_size.x, half_size.y)).distance;
}
