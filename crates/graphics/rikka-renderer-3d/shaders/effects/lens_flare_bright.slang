import rikka.effects.lens_flare;

[[vk::push_constant]] ConstantBuffer<RikkaGlarePush<Parameters>> push;

[shader("compute")]
[numthreads(8, 8, 1)]
void extract(uint3 id: SV_DispatchThreadID) {
    push.extract(id);
}
