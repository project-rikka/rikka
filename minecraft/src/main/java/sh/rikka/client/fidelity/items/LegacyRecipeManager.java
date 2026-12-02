package sh.rikka.client.fidelity.items;

import com.google.common.collect.ImmutableMultimap;
import com.google.common.collect.Multimap;
import java.util.Optional;
import net.minecraft.world.item.crafting.Recipe;
import net.minecraft.world.item.crafting.RecipeHolder;
import net.minecraft.world.item.crafting.RecipeInput;
import net.minecraft.world.item.crafting.RecipeType;
import net.minecraft.world.level.Level;

public final class LegacyRecipeManager {
	private final Multimap<RecipeType<?>, RecipeHolder<?>> byType;

	LegacyRecipeManager(Iterable<RecipeHolder<?>> recipes) {
		ImmutableMultimap.Builder<RecipeType<?>, RecipeHolder<?>> builder = ImmutableMultimap.builder();
		for (RecipeHolder<?> holder : recipes) {
			builder.put(holder.value().getType(), holder);
		}
		this.byType = builder.build();
	}

	@SuppressWarnings("unchecked")
	public <I extends RecipeInput, T extends Recipe<I>> Optional<RecipeHolder<T>> firstMatch(RecipeType<T> type, I input, Level level) {
		if (input.isEmpty()) {
			return Optional.empty();
		}
		return this.byType.get(type).stream()
			.map(holder -> (RecipeHolder<T>) holder)
			.filter(holder -> holder.value().matches(input, level))
			.findFirst();
	}
}
