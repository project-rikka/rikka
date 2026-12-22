implementing solve;

static const uint THREADS = 256u;
static const uint PLANNED = 64u;
static const uint FACES = BODY_CANDIDATES + SOLID_CANDIDATES + CLOTH_CANDIDATES;
static const uint FACE_VECS = 3u;
static const uint PLANE_VECS = FACE_VECS * FACES;
static const uint GOAL_VECS = 2u;
static const uint AIM_LEAN = 1u;
static const uint AIM_PLACED = 2u;
static const uint AIM_FOLDED = 3u;
static const uint AIM_LIFTED = 4u;
static const uint AIM_PULLED = 6u;
static const uint SHARE_VECS = 3u;
static const float AIR_DENSITY = 1.2;
static const float WIND_SCALE = 0.35;
static const float WIND_DRIFT = 0.6;
static const float FLUTTER_WIND = 3.0;
static const float HARD_PENALTY = 10000.0;
static const float PRESS_PENALTY = 500.0;
static const float FOLD_PENALTY = 250.0;
static const float TETHER_PENALTY = 8000.0;
static const float LIMIT_PENALTY = 250.0;
static const float BACKSTOP_PENALTY = 250.0;
static const float TAUT_PENALTY = 8000.0;
static const float TAUT_STRAIN = 0.1;
static const float RISE_SPEED = 0.5;
static const float SKIN = 0.02;
static const float SUNK = 0.008;
static const float ENTERED = 0.001;
static const float FOLLOW_TIME = 0.15;
static const float PRESSING = 0.7;
static const float PINCHED = 0.5;
static const float LINK_DAMPING = 30.0;
static const float INNER_FRICTION = 3.0;
static const float SEAM_STIFFNESS = 3600.0;
static const float SEAM_PACE = 2.0;
static const float SEWN_REACH = 0.005;
static const float EASED_STRAIN = 0.6;
static const float EASED_STIFFNESS = 5.0e4;
static const float GRIP_PACE = 2.0;
static const float OPPOSING = -0.1;
static const float STATIC_SPEED = 0.004;
static const float SETTLING_DAMP = 0.5;
static const uint COLD_FIT_ROUNDS = 24u;
static const uint START_FIT_ROUNDS = 2u;
static const uint FIT_ROUNDS = 1u;

struct Push {
    Jobs jobs;
    uint first_job;
    uint substep;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

static Job job;
static uint first = 0u;
static uint count = 0u;
static uint lane = 0u;
static uint planned = 0u;

groupshared uint ranges[PLANNED];
groupshared float4 shares[2u * THREADS * SHARE_VECS];

[ForceInline]
void enter(uint group, uint local) {
    job = pc.jobs[pc.first_job + group];
    lane = local;
    first = job.range.x;
    count = job.range.y;
    planned = min(2u * job.colours.y, PLANNED);
}

[ForceInline]
uint plan(uint index) {
    return index < planned ? shared_load(__getAddress(ranges[index])) : job.plan[job.colours.x + index];
}

[ForceInline]
bool mine(uint i) {
    return i - first < count;
}

[ForceInline]
bool is_seam(uint i) {
    return (uint(job.trait_vecs[TRAIT_VECS * i + 5u].w) & SEAM) != 0u;
}

[ForceInline]
float fastened(uint i) {
    if (!is_seam(i)) {
        return 0.0;
    }
    return job.piece_vecs[PIECE_VECS * asuint(job.trait_vecs[TRAIT_VECS * i + 3u].x) + PIECE_GRAB].y;
}

[ForceInline]
bool sewn(uint i) {
    return is_sewn(job.trait_vecs, job.piece_vecs, i, job.velocities[i]);
}

struct Ride {
    float3 x;
    float3 v;
    float3 centre;
};

[ForceInline]
Ride ridden(ReadVec4s pieces, uint index, float carry, float3 x, float3 v) {
    uint piece = PIECE_VECS * index;
    float total = float(job.steps.x);
    float4 pivot = pieces[piece];
    float3 felt = pieces[piece + PIECE_FELT].xyz;
    float3 carried = pieces[piece + PIECE_CARRIED].xyz;
    float4 turn = pieces[piece + PIECE_TURN];
    float angle = turn.w * lerp(pivot.w, 1.0, carry) / total;
    Ride ride;
    ride.centre = pivot.xyz + (felt + carried) * (float(pc.substep) / total);
    ride.x = ride.centre + rotate_about(x - ride.centre, turn.xyz, angle) + (carried + felt * carry) / total;
    ride.v = rotate_about(v, turn.xyz, angle);
    return ride;
}

[ForceInline]
float3 target(uint i, float alpha) {
    float3 from = asfloat(job.targets_from[TARGET_VECS * i].xyz);
    float3 to = asfloat(job.targets_to[TARGET_VECS * i].xyz);
    uint piece = PIECE_VECS * asuint(job.trait_vecs[TRAIT_VECS * i + 3u].x);
    float4 turn = job.piece_vecs[piece + PIECE_TURN];
    float3 motion = job.piece_vecs[piece + PIECE_FELT].xyz + job.piece_vecs[piece + PIECE_CARRIED].xyz;
    float3 pivot = job.piece_vecs[piece].xyz;
    float3 swept = pivot + motion + rotate_about(from - pivot, turn.xyz, turn.w);
    float3 carried = pivot + motion * alpha + rotate_about(from - pivot, turn.xyz, turn.w * alpha);
    return carried + (to - swept) * alpha;
}

[ForceInline]
float3 began(uint i) {
    return job.starts[i].xyz - job.aims[AIM_VECS * i + AIM_CARRY].xyz;
}

[ForceInline]
float3 target_normal(uint i, float alpha) {
    float3 from = unpack_direction(job.targets_from[TARGET_VECS * i].w);
    float3 to = unpack_direction(job.targets_to[TARGET_VECS * i].w);
    float3 mixed = lerp(from, to, alpha);
    float length_squared = dot(mixed, mixed);
    return length_squared > 1.0e-12 ? mixed * rsqrt(length_squared) : from;
}

[ForceInline]
float3 support(uint i) {
    return asfloat(job.targets_to[TARGET_VECS * i + 1u].xyz);
}

struct Symmetric {
    float3 diagonal;
    float3 off;

    [ForceInline]
    [mutating] void add_scaled_identity(float scale) {
        diagonal += float3(scale);
    }

    [ForceInline]
    [mutating] void add_outer(float3 n, float scale) {
        diagonal += n * n * scale;
        off += float3(n.x * n.y, n.x * n.z, n.y * n.z) * scale;
    }

    [ForceInline]
    [mutating] void add_across(float3 n, float scale) {
        add_scaled_identity(scale);
        add_outer(n, -scale);
    }

    [ForceInline]
    float3 solve(float3 force) {
        float xx = diagonal.x;
        float yy = diagonal.y;
        float zz = diagonal.z;
        float xy = off.x;
        float xz = off.y;
        float yz = off.z;
        float3 c0 = float3(yy * zz - yz * yz, xz * yz - xy * zz, xy * yz - xz * yy);
        float3 c1 = float3(c0.y, xx * zz - xz * xz, xy * xz - xx * yz);
        float3 c2 = float3(c0.z, c1.z, xx * yy - xy * xy);
        float determinant = xx * c0.x + xy * c0.y + xz * c0.z;
        return (c0 * force.x + c1 * force.y + c2 * force.z) / determinant;
    }
};
