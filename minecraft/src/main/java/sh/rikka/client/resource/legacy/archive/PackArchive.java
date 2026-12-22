package sh.rikka.client.resource.legacy.archive;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Optional;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

public interface PackArchive extends AutoCloseable {
	int MAX_ENTRY_BYTES = 64 << 20;

	static PackArchive open(Path path) throws IOException {
		return Files.isDirectory(path) ? DirectoryArchive.open(path) : ZipArchive.open(path);
	}

	static Optional<byte[]> readRoot(Path path, String name) throws IOException {
		if (Files.isDirectory(path)) {
			Path file = path.resolve(name);
			return Files.isRegularFile(file) ? Optional.of(Files.readAllBytes(file)) : Optional.empty();
		}
		try (ZipFile zip = new ZipFile(path.toFile())) {
			ZipEntry entry = zip.getEntry(name);
			if (entry == null) {
				return Optional.empty();
			}
			return Optional.of(inflate(zip, entry));
		}
	}

	static byte[] inflate(ZipFile zip, ZipEntry entry) throws IOException {
		try (InputStream in = zip.getInputStream(entry)) {
			byte[] bytes = in.readNBytes(MAX_ENTRY_BYTES + 1);
			if (bytes.length > MAX_ENTRY_BYTES) {
				throw new IOException("pack entry " + entry.getName() + " exceeds " + MAX_ENTRY_BYTES + " bytes");
			}
			return bytes;
		}
	}

	Set<String> entries();

	byte[] read(String entry) throws IOException;

	@Override
	void close() throws IOException;

	static String normalize(String entry) {
		String path = entry.replace('\\', '/');
		while (path.startsWith("/") || path.startsWith("./")) {
			path = path.substring(path.charAt(0) == '/' ? 1 : 2);
		}
		return path;
	}
}
