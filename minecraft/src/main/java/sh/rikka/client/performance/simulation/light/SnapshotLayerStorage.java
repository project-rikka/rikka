package sh.rikka.client.performance.simulation.light;

public interface SnapshotLayerStorage {
	LightSectionSnapshot rikka$publish();

	void rikka$view(LightSectionSnapshot snapshot);
}
