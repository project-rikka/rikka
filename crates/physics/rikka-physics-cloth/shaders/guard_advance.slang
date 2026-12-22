import cloth.guard;

struct Push {
    Vec4s now;
    Vec4s goal;
    Uints cuts;
    Uints pushes;
    ReadUints count;
    uint vertices;
    uint capacity;
    float ground;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

[shader("compute")]
[numthreads(128, 1, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    uint vertex = thread.x;
    if (vertex >= pc.vertices) {
        return;
    }
    float4 now = pc.now[vertex];
    float4 goal = pc.goal[vertex];
    float cut = pc.count[0] > pc.capacity ? 1.0 : asfloat(pc.cuts[vertex]);
    now.xyz = cut <= 0.0 ? goal.xyz : now.xyz + (goal.xyz - now.xyz) * (1.0 - cut);
    uint at = PUSH_WORDS * vertex;
    uint pushed = pc.pushes[at + 3u];
    if (now.w > 0.0) {
        if (pushed > 0u) {
            float3 by = float3(int3(pc.pushes[at], pc.pushes[at + 1u], pc.pushes[at + 2u])) * (PUSH_UNIT / (WEIGHT_UNIT * float(pushed)));
            by = clamp_length(by, goal.w);
            goal = float4(goal.xyz + by, max(goal.w - length(by), 0.0));
        }
        if (now.y >= pc.ground) {
            goal.y = max(goal.y, pc.ground);
        }
    }
    pc.now[vertex] = now;
    pc.goal[vertex] = goal;
    pc.cuts[vertex] = 0u;
    if (pushed > 0u) {
        for (uint word = 0u; word < PUSH_WORDS; ++word) {
            pc.pushes[at + word] = 0u;
        }
    }
}
