package sh.rikka.client.core.config;

import java.io.IOException;
import java.nio.channels.FileChannel;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class AtomicFiles {
	private static final Logger LOGGER = LoggerFactory.getLogger(AtomicFiles.class);

	private AtomicFiles() {
	}

	public static void write(Path target, Content content) throws IOException {
		Path directory = target.getParent();
		Files.createDirectories(directory);
		Path temporary = Files.createTempFile(directory, target.getFileName().toString(), ".tmp");
		try {
			content.writeTo(temporary);
			try (FileChannel channel = FileChannel.open(temporary, StandardOpenOption.WRITE)) {
				channel.force(true);
			}
			Files.move(temporary, target, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
		} finally {
			Files.deleteIfExists(temporary);
		}
	}

	public static void moveAside(Path file, String reason) throws IOException {
		Path backup = file.resolveSibling(file.getFileName() + "." + System.currentTimeMillis() + ".corrupt");
		Files.move(file, backup);
		LOGGER.warn("moved unreadable {} to {}: {}", file, backup, reason);
	}

	@FunctionalInterface
	public interface Content {
		void writeTo(Path file) throws IOException;
	}
}
