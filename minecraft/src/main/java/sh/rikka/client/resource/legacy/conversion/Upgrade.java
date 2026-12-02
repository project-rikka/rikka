package sh.rikka.client.resource.legacy.conversion;

import java.io.IOException;

@FunctionalInterface
public interface Upgrade {
	void apply(Conversion conversion) throws IOException;
}
