import cloth.guard;

static const float LEAST_SLACK = 0.003;
static const float MOST_SLACK = 0.03;
static const float HAND_REACH = 0.045;
static const float TOUCH_FRICTION = 15.0;

struct Push {
    Surfaces surfaces;
    Vec4s now;
    Vec4s goal;
    Uints tangles;
    ReadVec4s hands;
    uint listed;
    uint hand_count;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

bool in_a_hand(float3 at) {
    float nearest = FOREVER;
    for (uint hand = 0u; hand < pc.hand_count; ++hand) {
        nearest = min(nearest, distance(pc.hands[hand].xyz, at));
    }
    return nearest < HAND_REACH;
}

float strayed(Surface surface, float3 from, float3 to) {
    return distance(surface.carried(lerp(from, to, surface.pivot.w)), lerp(from, to, surface.shift.w));
}

float slack_of(Surface surface, uint particle, float travel) {
    bool beside = false;
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        beside = beside || surface.contacts[CONTACT_WORDS * particle + CLOTH_WORD + k] != NONE;
    }
    float met = 0.0;
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        if (surface.contacts[CONTACT_WORDS * particle + k] == NONE) {
            continue;
        }
        beside = true;
        uint at = (BODY_CANDIDATES * particle + k) * GEOMETRY_VECS;
        float4 g0 = surface.geometry[at];
        float4 g1 = surface.geometry[at + 1u];
        float4 g2 = surface.geometry[at + 2u];
        float4 g3 = surface.geometry[at + 3u];
        float4 g4 = surface.geometry[at + 4u];
        float a = strayed(surface, g0.xyz, g2.yzw);
        float b = strayed(surface, float3(g0.w, g1.xy), g3.xyz);
        float c = strayed(surface, float3(g1.zw, g2.x), float3(g3.w, g4.xy));
        met = max(met, max(a, max(b, c)));
    }
    return min(LEAST_SLACK + met + (beside ? travel : 0.0), MOST_SLACK);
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
        float4 now;
        float4 goal;
        float friction = 0.0;
        bool graspable = false;
        if (at >= surface.particles()) {
            uint vertex = at - surface.particles();
            now = float4(surface.carried(surface.held[vertex].xyz), BODY_MASS);
            goal = float4(surface.body_goal(vertex), 0.0);
            uint limb = surface.limb_of(vertex);
            graspable = surface.is_arm(limb);
            friction = graspable ? TOUCH_FRICTION * surface.touching(limb) : 1.0;
        } else if (surface.follows(at)) {
            now = surface.positions[at];
            goal = float4(now.xyz - surface.positions[surface.guide_of(at)].xyz, 0.0);
        } else {
            float3 began = surface.starts[at].xyz - surface.aims[AIM_VECS * at + AIM_CARRY].xyz;
            now = float4(surface.carried(began), SEWN_MASS);
            goal = float4(surface.positions[at].xyz, 0.0);
            friction = surface.traits[TRAIT_VECS * at + 5u].x;
            graspable = true;
            if (!surface.sewn(at)) {
                now.w = surface.traits[TRAIT_VECS * at + 2u].w;
                goal.w = slack_of(surface, at, distance(now.xyz, goal.xyz));
            }
        }
        pc.now[thread.x] = now;
        pc.goal[thread.x] = goal;
        pc.tangles[TANGLE_WORDS * thread.x + FRICTION] = asuint(friction);
        pc.tangles[TANGLE_WORDS * thread.x + IN_HAND] = graspable && in_a_hand(goal.xyz) ? 1u : 0u;
        if (at < surface.particles()) {
            pc.tangles[TANGLE_WORDS * thread.x + BODY_ASTRAY] = 0u;
            pc.tangles[TANGLE_WORDS * thread.x + CLOTH_ASTRAY] = 0u;
        }
        return;
    }
}
