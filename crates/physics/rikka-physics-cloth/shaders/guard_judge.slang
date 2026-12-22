import cloth.guard;

static const float CLEARANCE = 5.0e-5;
static const float DEEPEST_PUSH = 0.05;
static const float GRAZING = 0.002;
static const float STICTION = 2.0e-4;

struct Push {
    ReadVec4s now;
    ReadVec4s goal;
    ReadUints tangles;
    Uints cuts;
    Uints pushes;
    ReadUvec4s pairs;
    ReadFloats gaps;
    ReadUints count;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

void cut(uint vertex, float share) {
    queue_atomic_max(pc.cuts.at(vertex), asuint(clamp(share, 0.0, 1.0)));
}

void push(uint vertex, float3 by) {
    float weight = length(by) + LEAST_WEIGHT;
    int3 units = int3(round(by * (weight / PUSH_UNIT)));
    uint at = PUSH_WORDS * vertex;
    queue_atomic_add(pc.pushes.at(at), uint(units.x));
    queue_atomic_add(pc.pushes.at(at + 1u), uint(units.y));
    queue_atomic_add(pc.pushes.at(at + 2u), uint(units.z));
    queue_atomic_add(pc.pushes.at(at + 3u), uint(round(weight / WEIGHT_UNIT)));
}

Approach approach_of(bool edges, float3 at[4]) {
    if (edges) {
        return edge_approach(at[0], at[1], at[2], at[3]);
    }
    return vertex_approach(at[0], at[1], at[2], at[3]);
}

[shader("compute")]
[numthreads(JUDGED_PER_GROUP, 1, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    uint slot = thread.x;
    if (slot >= pc.count[0]) {
        return;
    }
    uint4 packed = pc.pairs[slot];
    bool edges = (packed.x & EDGE_PAIR) != 0u;
    uint tangle = (packed.x & BODY_PAIR) != 0u ? BODY_TANGLE : CLOTH_TANGLE;
    bool pressing = (packed.y & PRESSING_PAIR) != 0u;
    uint ids[4] = { packed.x & VERTEX_MASK, packed.y & VERTEX_MASK, packed.z, packed.w };
    uint first = edges ? 2u : 1u;
    float4 now[4];
    float3 goal[4];
    bool sewn = false;
    bool tangled = true;
    bool crossing = false;
    uint astray = 0u;
    bool grasped = tangle == BODY_TANGLE;
    uint strays = edges ? (tangle == BODY_TANGLE ? 2u : 4u) : 1u;
    for (uint k = 0u; k < 4u; ++k) {
        uint at = TANGLE_WORDS * ids[k];
        grasped = grasped && pc.tangles[at + IN_HAND] != 0u;
        bool here_tangled = pc.tangles[at + tangle] != 0u;
        tangled = tangled && here_tangled;
        crossing = crossing || here_tangled;
        astray = max(astray, k < strays ? pc.tangles[at + tangle + TO_ASTRAY] : 0u);
        now[k] = pc.now[ids[k]];
        sewn = sewn || now[k].w == SEWN_MASS;
        goal[k] = pc.goal[ids[k]].xyz;
    }
    if (astray == INSIDE || (tangled && astray != 0u) || (pressing && crossing) || grasped) {
        return;
    }
    float3 here[4] = { now[0].xyz, now[1].xyz, now[2].xyz, now[3].xyz };
    Approach approach = approach_of(edges, here);
    float3 n = approach.normal;
    if (all(n == float3(0.0))) {
        for (uint k = 0u; k < 4u; ++k) {
            cut(ids[k], 1.0);
        }
        return;
    }
    float3 origin = now[0].xyz;
    float from[4];
    float to[4];
    float near_first = FOREVER;
    float near_second = -FOREVER;
    float end_first = FOREVER;
    float end_second = -FOREVER;
    for (uint k = 0u; k < 4u; ++k) {
        from[k] = dot(now[k].xyz - origin, n);
        to[k] = dot(goal[k] - origin, n);
        if (k < first) {
            near_first = min(near_first, from[k]);
            end_first = min(end_first, to[k]);
        } else {
            near_second = max(near_second, from[k]);
            end_second = max(end_second, to[k]);
        }
    }
    float low = max(near_second, end_second);
    float high = min(near_first, end_first);
    if (high - low < 2.0 * CLEARANCE) {
        float closing_first = max(near_first - end_first, 0.0);
        float closing_second = max(end_second - near_second, 0.0);
        float closing = closing_first + closing_second;
        float room = max(near_first - near_second - 2.0 * CLEARANCE, 0.0);
        float share = closing > 0.0 ? closing_second / closing : 0.5;
        float wall_second = near_second + room * share;
        float wall_first = near_first - room * (1.0 - share);
        for (uint k = 0u; k < 4u; ++k) {
            if (sewn && now[k].w == BODY_MASS) {
                continue;
            }
            if (k < first) {
                if (to[k] < wall_first) {
                    cut(ids[k], (wall_first - to[k]) / max(from[k] - to[k], 1.0e-12));
                }
            } else if (to[k] > wall_second) {
                cut(ids[k], (to[k] - wall_second) / max(to[k] - from[k], 1.0e-12));
            }
        }
    }
    float gap = pc.gaps[slot];
    float end = 0.0;
    float yielding = 0.0;
    float weights[4] = { approach.weights.x, approach.weights.y, approach.weights.z, approach.weights.w };
    for (uint k = 0u; k < 4u; ++k) {
        end += (k < first ? 1.0 : -1.0) * weights[k] * to[k];
        yielding += weights[k] * weights[k] * max(now[k].w, 0.0);
    }
    if (end < gap && yielding > 0.0) {
        float met = approach.apart > gap ? (approach.apart - gap) / (approach.apart - end) : 0.0;
        for (uint k = 0u; k < 4u; ++k) {
            here[k] = lerp(here[k], goal[k], met);
        }
        if (approach_of(edges, here).apart > gap + GRAZING) {
            return;
        }
        float depth = min(gap - end, DEEPEST_PUSH);
        float3 slid = float3(0.0);
        float rough_first = 0.0;
        float rough_second = 0.0;
        for (uint k = 0u; k < 4u; ++k) {
            float rough = weights[k] * asfloat(pc.tangles[TANGLE_WORDS * ids[k] + FRICTION]);
            rough_first += k < first ? rough : 0.0;
            rough_second += k < first ? 0.0 : rough;
            slid += (goal[k] - now[k].xyz) * (k < first ? weights[k] : -weights[k]);
        }
        slid -= n * dot(slid, n);
        float friction = tangle == BODY_TANGLE ? rough_first * rough_second : 0.5 * (rough_first + rough_second);
        float3 apart = n * depth - clamp_length(slid, friction * (depth + STICTION));
        for (uint k = 0u; k < 4u; ++k) {
            float amount = weights[k] * max(now[k].w, 0.0) / yielding;
            if (amount > 0.0) {
                push(ids[k], apart * (k < first ? amount : -amount));
            }
        }
    }
}
