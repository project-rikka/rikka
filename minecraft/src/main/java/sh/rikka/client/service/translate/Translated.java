package sh.rikka.client.service.translate;

import java.util.Optional;

public record Translated(String html, Optional<String> detected) {
}
