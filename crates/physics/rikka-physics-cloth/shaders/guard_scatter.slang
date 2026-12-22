import cloth.guard;

static const float BODY_LAG = 0.1;
static const float LEAST_LAG = 0.005;
static const float PATIENCE = 0.5;
static const float CATCHING_UP = 0.5;
static const float SEAM_LAG = 0.03;
static const float STILL_SHEET = 0.015;
static const float STILL_STRAND = 0.005;

struct Push {
    Surfaces surfaces;
    ReadVec4s now;
    ReadVec4s goal;
    uint listed;
    float span;
    float step_span;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

float4 trailing(uint vertex, float waited) {
    float3 now = pc.now[vertex].xyz;
    float3 goal = pc.goal[vertex].xyz;
    float behind = distance(now, goal);
    if (behind <= LEAST_LAG) {
        return float4(now, 0.0);
    }
    float waiting = waited + pc.span;
    float allowed = BODY_LAG * min(1.0 - (waiting - PATIENCE) / CATCHING_UP, 1.0);
    return behind > allowed ? float4(goal, 0.0) : float4(now, waiting);
}

[shader("compute")]
[numthreads(128, 1, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    uint at = thread.x;
    for (uint figure = 0u; figure < pc.listed; ++figure) {
        Surface surface = pc.surfaces[figure];
        if (at >= surface.vertices()) {
            at -= surface.vertices();
            continue;
        }
        if (at >= surface.particles()) {
            uint vertex = at - surface.particles();
            surface.held[vertex] = trailing(thread.x, surface.held[vertex].w);
            return;
        }
        if (surface.follows(at)) {
            uint guide = surface.cloth_vertex(surface.guide_of(at));
            surface.positions[at] = float4(pc.now[guide].xyz + pc.goal[thread.x].xyz, 0.0);
            return;
        }
        float4 now = pc.now[thread.x];
        if (now.w == SEWN_MASS) {
            float3 goal = pc.goal[thread.x].xyz;
            surface.positions[at] = float4(distance(now.xyz, goal) > SEAM_LAG ? goal : now.xyz, 0.0);
            return;
        }
        float3 corrected = (now.xyz - surface.positions[at].xyz) / pc.span;
        float strength = dot(corrected, corrected);
        surface.positions[at] = float4(now.xyz, 0.0);
        if (pc.step_span > 0.0) {
            float speed = distance(now.xyz, surface.step_start[at].xyz) / pc.step_span;
            queue_atomic_max(surface.fastest.at(0), asuint(speed));
        }
        float4 velocity = surface.velocities[at];
        float opposed = strength > 1.0e-12 ? clamp(-dot(velocity.xyz, corrected) / strength, 0.0, 1.0) : 0.0;
        float3 kept = velocity.xyz + corrected * opposed;
        float rubbed = surface.traits[TRAIT_VECS * at + 5u].x * sqrt(strength);
        kept *= max(1.0 - rubbed / max(length(kept), 1.0e-9), 0.0);
        float still = surface.is_sheet(at) ? STILL_SHEET : STILL_STRAND;
        surface.velocities[at] = float4(kept * min(length(kept) / still, 1.0), velocity.w);
        return;
    }
}
