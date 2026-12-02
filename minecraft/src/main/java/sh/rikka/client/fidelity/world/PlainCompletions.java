package sh.rikka.client.fidelity.world;

import com.mojang.brigadier.suggestion.Suggestions;
import java.util.concurrent.CompletableFuture;

public interface PlainCompletions {
	Expectation rikka$expectCompletion();

	record Expectation(int id, CompletableFuture<Suggestions> reply) {
	}
}
