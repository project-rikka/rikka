import canvas.instance;
import canvas.sdf;

static const float LENS_FAR = 16384.0;
static const float GRAZING = 1.0e-6;
static const float2 TOWARDS_LIGHT = float2(-0.5, -0.8660254);
static const float COUNTERLIGHT = 0.5;
static const float FIXED_POINT = 1.0 / 2048.0;

struct Refracted {
    float2 shift;
    float glint;
}

float2 lens_pair(uint packed) {
    return float2(float(packed & 0xFFFFu), float(packed >> 16u)) * FIXED_POINT;
}

float lens_ring() {
    return lens_pair(pc.highlight_rim).y + 0.5;
}

bool lens_is(uint form) {
    return (pc.form & form) != 0u;
}

uint lens_side() {
    return pc.form >> FORM_SIDE_SHIFT;
}

float2 lens_canon(float2 v) {
    switch (lens_side()) {
    case 1u:
        return float2(v.x, -v.y);
    case 2u:
        return v.yx;
    case 3u:
        return float2(v.y, -v.x);
    default:
        return v;
    }
}

float2 lens_world(float2 v) {
    switch (lens_side()) {
    case 1u:
        return float2(v.x, -v.y);
    case 2u:
        return v.yx;
    case 3u:
        return float2(-v.y, v.x);
    default:
        return v;
    }
}

Border nearer(Border a, Border b) {
    if (b.distance > a.distance) {
        return b;
    }
    return a;
}

Border notch(float2 p, float2 corner, float toward) {
    float2 away = float2((corner.x - p.x) * toward, corner.y - p.y);
    if (max(away.x, away.y) <= 0.0) {
        if (away.y >= away.x) {
            return { -away.y, float2(0.0, 1.0) };
        }
        return { -away.x, float2(toward, 0.0) };
    }
    float2 clear = max(away, float2(0.0));
    float apart = length(clear);
    return { -apart, float2(clear.x * toward, clear.y) / apart };
}

Border hollow(float2 p, float2 centre, float radius) {
    float2 inward = centre - p;
    float apart = max(length(inward), GRAZING);
    return { radius - apart, inward / apart };
}

Border around(float2 p, float2 centre, float2 half_size, float4 radii, float limit) {
    Border border = border_within(p - centre, half_size, radii, limit);
    return { -border.distance, -border.normal };
}

Border cove(float2 p, float from, float to, float seam, float4 rounded) {
    float2 half_size = float2(max((to - from) * 0.5, 0.0), LENS_FAR);
    float2 centre = float2((from + to) * 0.5, seam + LENS_FAR);
    return around(p, centre, half_size, rounded, min(pc.cove_radius, half_size.x));
}

Border lens_lone(float2 p, float4 radii, float roundest) {
    float2 half_size = pc.host.zw * 0.5;
    return border_within(p, half_size, max(radii, float4(roundest)), min(half_size.x, half_size.y));
}

Border lens_joint(float2 p, float roundest) {
    float2 half_size = pc.host.zw * 0.5;
    float seam = half_size.y;
    float2 span = float2(pc.limb_start, pc.limb_end) - pc.host.x - half_size.x;
    float right = pc.radii.z;
    float left = pc.radii.w;
    float2 mouth = span + float2(-left, right);
    float bottom = seam + pc.limb_height;

    float4 top = float4(max(pc.radii.xy, float2(roundest)), 0.0, 0.0);
    float2 far = float2(0.0, LENS_FAR);
    Border border = border_within(p - far, half_size + far, top, min(half_size.x, half_size.y));
    float2 coves = float2(pc.cove_start, pc.cove_end) - pc.host.x - half_size.x;
    border = nearer(border, cove(p, coves.x, mouth.x, seam, float4(pc.cove_radius, 0.0, 0.0, 0.0)));
    border = nearer(border, cove(p, mouth.y, coves.y, seam, float4(0.0, pc.cove_radius, 0.0, 0.0)));
    if (left > 0.0) {
        border = nearer(border, hollow(p, float2(mouth.x, seam + left), left));
    }
    if (right > 0.0) {
        border = nearer(border, hollow(p, float2(mouth.y, seam + right), right));
    }
    border = nearer(border, notch(p, float2(span.x, seam + left), -1.0));
    border = nearer(border, notch(p, float2(span.y, seam + right), 1.0));
    if (p.y >= seam + max(left, right)) {
        float2 limb = float2((span.y - span.x) * 0.5, LENS_FAR);
        float2 centre = float2((span.x + span.y) * 0.5, bottom - LENS_FAR);
        border = nearer(border, border_within(p - centre, limb, float4(0.0, 0.0, right, left),
                                              min(limb.x, pc.limb_height * 0.5)));
    } else {
        border = nearer(border, { p.y - bottom, float2(0.0, 1.0) });
    }
    if (p.y >= seam || lens_is(FORM_FRAMED)) {
        return border;
    }

    float apart = length(float2(max(max(mouth.x - p.x, p.x - mouth.y), 0.0), seam - p.y));
    float eased = max(pc.bevel, lens_ring());
    float weight = smoothstep(eased, 2.0 * eased, apart);
    if (weight <= 0.0) {
        return border;
    }
    Border own = lens_lone(p, float4(pc.radii.xy, 0.0, 0.0), roundest);
    float2 turned = lerp(border.normal, own.normal, weight);
    return { lerp(border.distance, own.distance, weight), turned / max(length(turned), GRAZING) };
}

Border lens_border(float2 p, float roundest) {
    if (lens_is(FORM_RING)) {
        return around(p, float2(0.0), pc.host.zw * 0.5, pc.radii, pc.radii.x);
    }
    if (lens_is(FORM_JOINED)) {
        return lens_joint(p, roundest);
    }
    return lens_lone(p, pc.radii, roundest);
}

float lens_bend(float along) {
    float u = 1.0 - clamp(along, 0.0, 1.0);
    float u2 = u * u;
    float falling = sqrt(max(1.0 - u2 * u2, GRAZING));
    float slope = u2 * u / (falling * sqrt(falling));
    float cos_in = rsqrt(1.0 + slope * slope);
    float sin_in = slope * cos_in;
    float sin_out = sin_in / lens_pair(pc.ior_dispersion).x;
    float cos_out = sqrt(1.0 - sin_out * sin_out);
    return (sin_in * cos_out - cos_in * sin_out) / (cos_in * cos_out + sin_in * sin_out);
}

float lens_glint(Border edge, float2 facing) {
    float highlight = lens_pair(pc.highlight_rim).x;
    float ring = clamp(lens_ring() + edge.distance, 0.0, 1.0);
    float lit = dot(facing, TOWARDS_LIGHT);
    return highlight * ring * lit * lit * ((lit < 0.0) ? COUNTERLIGHT : 1.0);
}

Refracted lens_at(float2 pos) {
    float2 p = lens_canon(pos) - pc.host.xy - pc.host.zw * 0.5;
    Border bent = lens_border(p, pc.bevel / CORNER_REACH);
    float depth = -bent.distance;
    float2 shift = float2(0.0);
    if (pc.bevel > 0.0 && depth < pc.bevel) {
        shift = lens_world(-bent.normal) * lens_bend(depth / pc.bevel) * pc.depth;
    }
    if (depth >= lens_ring()) {
        return { shift, 0.0 };
    }
    Border edge = lens_border(p, 0.0);
    return { shift, lens_glint(edge, lens_world(edge.normal)) };
}
