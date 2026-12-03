package sh.rikka.client.mods.preview;

public enum PreviewMode {
	FULL,
	COMPACT;

	PreviewMode other() {
		return this == FULL ? COMPACT : FULL;
	}
}
