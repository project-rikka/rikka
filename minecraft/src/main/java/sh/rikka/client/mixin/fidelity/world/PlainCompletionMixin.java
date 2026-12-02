package sh.rikka.client.mixin.fidelity.world;

import com.mojang.brigadier.suggestion.Suggestions;
import java.util.concurrent.CompletableFuture;
import net.minecraft.client.multiplayer.ClientSuggestionProvider;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import sh.rikka.client.fidelity.world.PlainCompletions;

@Mixin(ClientSuggestionProvider.class)
abstract class PlainCompletionMixin implements PlainCompletions {
	@Shadow
	private int pendingSuggestionsId;

	@Shadow
	private @Nullable CompletableFuture<Suggestions> pendingSuggestionsFuture;

	@Override
	public Expectation rikka$expectCompletion() {
		if (this.pendingSuggestionsFuture != null) {
			this.pendingSuggestionsFuture.cancel(false);
		}
		this.pendingSuggestionsFuture = new CompletableFuture<>();
		return new Expectation(++this.pendingSuggestionsId, this.pendingSuggestionsFuture);
	}
}
