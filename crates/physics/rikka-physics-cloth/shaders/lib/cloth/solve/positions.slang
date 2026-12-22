implementing solve;

public interface IPositions {
    static float3 position(uint i);
    static void place(uint i, float3 p);
    static void load();
    static void store(uint i, float3 x);
    static void exchange();
}

public struct CachedPositions<let N : int> : IPositions {
    static groupshared float4 cached[N];

    static float3 position(uint i) {
        return shared_load(__getAddress(cached[i - first])).xyz;
    }

    static void place(uint i, float3 p) {
        shared_store(__getAddress(cached[i - first]), float4(p, 0.0));
    }

    static void load() {
        for (uint i = first + lane; i < first + count; i += THREADS) {
            place(i, job.positions[i].xyz);
        }
    }

    static void store(uint i, float3 x) {
        job.positions[i] = float4(x, 0.0);
    }

    static void exchange() {
        group_barrier();
    }
}

public struct GlobalPositions : IPositions {
    static float3 position(uint i) {
        return job.positions[i].xyz;
    }

    static void place(uint i, float3 p) {
        job.positions[i] = float4(p, 0.0);
    }

    static void load() {}

    static void store(uint i, float3 x) {}

    static void exchange() {
        sync();
    }
}

public extern struct Positions : IPositions;

float3 position(uint i) {
    return Positions.position(i);
}

void place(uint i, float3 p) {
    Positions.place(i, p);
}
