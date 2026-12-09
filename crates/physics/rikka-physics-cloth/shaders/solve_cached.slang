import cloth.solve;

export struct Positions : IPositions = CachedPositions<1024>;

[shader("compute")]
[numthreads(256, 1, 1)]
void main(uint3 group : SV_GroupID, uint3 local : SV_GroupThreadID) {
    solve(group.x, local.x);
}
