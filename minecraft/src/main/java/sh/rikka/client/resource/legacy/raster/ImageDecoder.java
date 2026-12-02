package sh.rikka.client.resource.legacy.raster;

import java.io.IOException;

@FunctionalInterface
public interface ImageDecoder {
	Raster decode(byte[] png) throws IOException;
}
