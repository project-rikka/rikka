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
    for (uint at = lane; at < planned; at += THREADS) {
        shared_store(__getAddress(ranges[at]), job.plan[job.colours.x + at]);
    }
    Positions.load();
    sync();
    float h = job.step.x;
    uint substeps = job.steps.x;
    uint iterations = job.figure.z;
    bool grabbing = job.flags.y != 0u;
    uint substep = pc.substep;
    float before = float(substep) / float(substeps);
    float alpha = float(substep + 1u) / float(substeps);
    float time = job.step.y + float(substep + 1u) * h;
    predict(alpha, h, time);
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
        grip(alpha, h);
        sync();
    }
    finish(alpha, h);
    sync();
    if (substep + 1u == substeps) {
        follow();
        sync();
    }
    for (uint i = first + lane; i < first + count; i += THREADS) {
        Positions.store(i, position(i));
    }
}
