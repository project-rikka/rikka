import cloth.guard;

struct Push {
    Uints count;
    uint capacity;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

[shader("compute")]
[numthreads(1, 1, 1)]
void main() {
    uint kept = pc.count[0] <= pc.capacity ? pc.count[0] : 0u;
    pc.count[1] = (kept + JUDGED_PER_GROUP - 1u) / JUDGED_PER_GROUP;
    pc.count[2] = 1u;
    pc.count[3] = 1u;
    pc.count[4] = max(pc.count[4], pc.count[0]);
}
