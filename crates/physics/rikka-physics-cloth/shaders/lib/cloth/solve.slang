module solve;

__exported import cloth.common;
__exported import cloth.world;
__exported import cloth.job;

__include "solve/state";
__include "solve/positions";
__include "solve/predict";
__include "solve/elements";

public void solve(uint group, uint local) {
    enter(group, local);
    if (lane == 0u) {
        shared_store(__getAddress(fastest), 0u);
    }
    for (uint at = lane; at < planned; at += THREADS) {
        shared_store(__getAddress(ranges[at]), job.plan[job.colours.x + at]);
    }
    Positions.load();
    sync();
    float h = job.step.x;
    uint substeps = job.steps.y;
    uint iterations = job.figure.z;
    bool grabbing = job.flags.w != 0u;
    for (uint s = 0u; s < substeps; ++s) {
        uint substep = job.steps.x + s;
        float before = float(s) / float(substeps);
        float alpha = float(s + 1u) / float(substeps);
        float time = job.step.y + float(substep + 1u) * h;
        predict(substep, alpha, h, time);
        sync();
        prepare(before, alpha, h);
        fits(true, h);
        sync();
        fold();
        sync();
        for (uint iteration = 0u; iteration < iterations; ++iteration) {
            fits(false, h);
            sync();
            sweep(alpha, h);
        }
        if (grabbing) {
            grip(alpha, false);
            sync();
        }
        finish(h);
        sync();
    }
    follow();
    sync();
    bool measuring = job.steps.w != NONE;
    float span = float(substeps) * h;
    for (uint i = first + lane; i < first + count; i += THREADS) {
        float3 x = position(i);
        Positions.store(i, x);
        if (measuring && job.traits[i].a.x != 0.0) {
            float speed = distance(x, job.epoch_start[i].xyz) / span;
            shared_atomic_max(__getAddress(fastest), asuint(speed));
        }
    }
    sync();
    if (measuring && lane == 0u) {
        queue_atomic_max(job.stats.at(STATS_WORDS * job.steps.w), shared_load(__getAddress(fastest)));
    }
}
