package sh.rikka.client.fidelity.items;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersionRange;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.data.recipes.RecipeBuilder;
import net.minecraft.data.recipes.RecipeCategory;
import net.minecraft.network.protocol.game.ClientboundContainerSetSlotPacket;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.tags.ItemTags;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.CraftingContainer;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.ItemStackTemplate;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.crafting.AbstractCookingRecipe;
import net.minecraft.world.item.crafting.BannerDuplicateRecipe;
import net.minecraft.world.item.crafting.BookCloningRecipe;
import net.minecraft.world.item.crafting.CookingBookCategory;
import net.minecraft.world.item.crafting.CraftingBookCategory;
import net.minecraft.world.item.crafting.CraftingInput;
import net.minecraft.world.item.crafting.CraftingRecipe;
import net.minecraft.world.item.crafting.DyeRecipe;
import net.minecraft.world.item.crafting.FireworkRocketRecipe;
import net.minecraft.world.item.crafting.ImbueRecipe;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.MapExtendingRecipe;
import net.minecraft.world.item.crafting.Recipe;
import net.minecraft.world.item.crafting.RecipeHolder;
import net.minecraft.world.item.crafting.RecipeType;
import net.minecraft.world.item.crafting.RepairItemRecipe;
import net.minecraft.world.item.crafting.ShapedRecipe;
import net.minecraft.world.item.crafting.ShapedRecipePattern;
import net.minecraft.world.item.crafting.ShapelessRecipe;
import net.minecraft.world.item.crafting.ShieldDecorationRecipe;
import net.minecraft.world.item.crafting.SmeltingRecipe;
import net.minecraft.world.item.crafting.TransmuteRecipe;
import net.minecraft.world.item.crafting.TransmuteResult;
import net.minecraft.world.level.ItemLike;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyRecipes {
	private static final String NAMESPACE = "rikka";
	private static final int DEFAULT_COOK_TICKS = 200;
	private static final int FIREWORK_ROCKET_COUNT = 3;
	private static final int TIPPED_ARROW_COUNT = 8;
	private static final int CRAFTING_RESULT_SLOT = 0;
	private static final Object LOCK = new Object();
	private static @Nullable Cache cache;

	private LegacyRecipes() {
	}

	public static LegacyRecipeManager manager(RegistryAccess registries) {
		ProtocolVersion version = ServerVersion.current();
		synchronized (LOCK) {
			Cache current = cache;
			if (current == null || current.version != version || current.registries != registries) {
				current = new Cache(version, registries, new LegacyRecipeManager(build(version, registries)));
				cache = current;
			}
			return current.manager;
		}
	}

	public static void updateCraftingResult(AbstractContainerMenu menu, CraftingContainer container) {
		ClientPacketListener connection = Minecraft.getInstance().getConnection();
		ClientLevel level = Minecraft.getInstance().level;
		if (connection == null || level == null) {
			return;
		}
		CraftingInput input = container.asCraftInput();
		ItemStack result = manager(connection.registryAccess())
			.firstMatch(RecipeType.CRAFTING, input, level)
			.map(holder -> holder.value().assemble(input))
			.orElse(ItemStack.EMPTY);
		connection.handleContainerSetSlot(new ClientboundContainerSetSlotPacket(menu.containerId, menu.getStateId(), CRAFTING_RESULT_SLOT, result));
	}

	private record Cache(ProtocolVersion version, RegistryAccess registries, LegacyRecipeManager manager) {
	}

	private static List<RecipeHolder<?>> build(ProtocolVersion version, RegistryAccess registries) {
		List<RecipeHolder<?>> recipes = new ArrayList<>();
		List<LegacyRecipe> legacy = Recipes.INSTANCE.entries;
		for (int index = 0; index < legacy.size(); index++) {
			LegacyRecipe recipe = legacy.get(index);
			if (!recipe.versions().contains(version)) {
				continue;
			}
			ResourceKey<Recipe<?>> key = ResourceKey.create(Registries.RECIPE, Identifier.fromNamespaceAndPath(NAMESPACE, "recipe/" + index));
			recipes.add(new RecipeHolder<>(key, recipe.toRecipe()));
		}
		int special = 0;
		for (CraftingRecipe recipe : specialRecipes(version, registries)) {
			String name = recipe.getClass().getSimpleName().replace("Recipe", "").toLowerCase(Locale.ROOT);
			ResourceKey<Recipe<?>> key = ResourceKey.create(Registries.RECIPE, Identifier.fromNamespaceAndPath(NAMESPACE, "recipe/special_" + name + (special == 0 ? "" : special)));
			recipes.add(new RecipeHolder<>(key, recipe));
			special++;
		}
		return recipes;
	}

	private static List<CraftingRecipe> specialRecipes(ProtocolVersion version, RegistryAccess registries) {
		List<CraftingRecipe> recipes = new ArrayList<>();
		recipes.add(dyeRecipe(registries, Items.LEATHER_HELMET));
		recipes.add(dyeRecipe(registries, Items.LEATHER_CHESTPLATE));
		recipes.add(dyeRecipe(registries, Items.LEATHER_LEGGINGS));
		recipes.add(dyeRecipe(registries, Items.LEATHER_BOOTS));
		recipes.add(dyeRecipe(registries, Items.LEATHER_HORSE_ARMOR));
		recipes.add(new TransmuteRecipe(RecipeBuilder.createCraftingCommonInfo(true), RecipeBuilder.createCraftingBookInfo(RecipeCategory.MISC, "map_cloning"), Ingredient.of(Items.FILLED_MAP), Ingredient.of(Items.MAP), TransmuteRecipe.FULL_RANGE_MATERIAL_COUNT, new TransmuteResult(Items.FILLED_MAP), true));
		recipes.add(new MapExtendingRecipe(Ingredient.of(Items.FILLED_MAP), Ingredient.of(Items.PAPER), new TransmuteResult(Items.FILLED_MAP)));
		recipes.add(new FireworkRocketRecipe(Ingredient.of(Items.PAPER), Ingredient.of(Items.GUNPOWDER), Ingredient.of(Items.FIREWORK_STAR), new ItemStackTemplate(Items.FIREWORK_ROCKET, FIREWORK_ROCKET_COUNT)));
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_11)) {
			recipes.add(new ShulkerBoxColoringRecipe());
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_9)) {
			recipes.add(new ImbueRecipe(RecipeBuilder.createCraftingCommonInfo(true), RecipeBuilder.createCraftingBookInfo(RecipeCategory.MISC, "tipped_arrow"), Ingredient.of(Items.LINGERING_POTION), Ingredient.of(Items.ARROW), new ItemStackTemplate(Items.TIPPED_ARROW, TIPPED_ARROW_COUNT)));
			recipes.add(new ShieldDecorationRecipe(Ingredient.of(registries.getOrThrow(ItemTags.BANNERS)), Ingredient.of(Items.SHIELD), new ItemStackTemplate(Items.SHIELD)));
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_8)) {
			recipes.add(new RepairItemRecipe());
			Items.BANNER.forEach(item -> recipes.add(new BannerDuplicateRecipe(Ingredient.of(item), new ItemStackTemplate(item))));
			recipes.add(new AddBannerPatternRecipe());
		}
		recipes.add(new BookCloningRecipe(Ingredient.of(Items.WRITTEN_BOOK), Ingredient.of(Items.WRITABLE_BOOK), BookCloningRecipe.DEFAULT_BOOK_GENERATION_RANGES, new ItemStackTemplate(Items.WRITTEN_BOOK)));
		return recipes;
	}

	private static DyeRecipe dyeRecipe(RegistryAccess registries, Item result) {
		return new DyeRecipe(
			RecipeBuilder.createCraftingCommonInfo(true),
			RecipeBuilder.createCraftingBookInfo(RecipeCategory.MISC, "dyed_armor"),
			Ingredient.of(result),
			Ingredient.of(registries.getOrThrow(ItemTags.DYES)),
			new ItemStackTemplate(result)
		);
	}

	private static Item itemById(Identifier id) {
		return BuiltInRegistries.ITEM.getOptional(id).orElseThrow(() -> new IllegalStateException("unknown item " + id));
	}

	private static Ingredient ingredient(List<Item> items) {
		return Ingredient.of(items.toArray(new ItemLike[0]));
	}

	private static List<Item> items(JsonArray ids) {
		List<Item> items = new ArrayList<>();
		for (JsonElement id : ids) {
			items.add(itemById(Identifier.parse(id.getAsString())));
		}
		return items;
	}

	private sealed interface LegacyRecipe permits ShapedLegacy, ShapelessLegacy, SmeltingLegacy {
		ProtocolVersionRange versions();

		Recipe<?> toRecipe();
	}

	private record Output(Item item, int count) {
		static Output from(JsonObject object) {
			return new Output(itemById(Identifier.parse(object.get("id").getAsString())), object.has("count") ? object.get("count").getAsInt() : 1);
		}

		ItemStackTemplate toTemplate() {
			return new ItemStackTemplate(this.item, this.count);
		}
	}

	private record ShapedLegacy(String group, Output result, List<String> pattern, Map<Character, List<Item>> legend, ProtocolVersionRange versions) implements LegacyRecipe {
		static ShapedLegacy from(JsonObject object, ProtocolVersionRange versions) {
			List<String> pattern = new ArrayList<>();
			for (JsonElement row : object.getAsJsonArray("pattern")) {
				pattern.add(row.getAsString());
			}
			Map<Character, List<Item>> legend = new HashMap<>();
			for (Map.Entry<String, JsonElement> entry : object.getAsJsonObject("legend").entrySet()) {
				legend.put(entry.getKey().charAt(0), items(entry.getValue().getAsJsonArray()));
			}
			return new ShapedLegacy(groupOf(object), Output.from(object.getAsJsonObject("result")), pattern, legend, versions);
		}

		@Override
		public Recipe<?> toRecipe() {
			Map<Character, Ingredient> ingredients = new HashMap<>();
			this.legend.forEach((symbol, items) -> ingredients.put(symbol, ingredient(items)));
			return new ShapedRecipe(
				new Recipe.CommonInfo(false),
				new CraftingRecipe.CraftingBookInfo(CraftingBookCategory.MISC, this.group),
				ShapedRecipePattern.of(ingredients, this.pattern),
				this.result.toTemplate()
			);
		}
	}

	private record ShapelessLegacy(String group, Output result, List<List<Item>> ingredients, ProtocolVersionRange versions) implements LegacyRecipe {
		static ShapelessLegacy from(JsonObject object, ProtocolVersionRange versions) {
			List<List<Item>> ingredients = new ArrayList<>();
			for (JsonElement ingredient : object.getAsJsonArray("ingredients")) {
				ingredients.add(items(ingredient.getAsJsonArray()));
			}
			return new ShapelessLegacy(groupOf(object), Output.from(object.getAsJsonObject("result")), ingredients, versions);
		}

		@Override
		public Recipe<?> toRecipe() {
			return new ShapelessRecipe(
				new Recipe.CommonInfo(false),
				new CraftingRecipe.CraftingBookInfo(CraftingBookCategory.MISC, this.group),
				this.result.toTemplate(),
				this.ingredients.stream().map(LegacyRecipes::ingredient).toList()
			);
		}
	}

	private record SmeltingLegacy(Output result, List<Item> input, float experience, ProtocolVersionRange versions) implements LegacyRecipe {
		static SmeltingLegacy from(JsonObject object, ProtocolVersionRange versions) {
			List<Item> input = new ArrayList<>();
			for (JsonElement id : object.getAsJsonArray("input")) {
				input.add(itemById(Identifier.parse(id.getAsString())));
			}
			return new SmeltingLegacy(Output.from(object.getAsJsonObject("result")), input, object.get("experience").getAsFloat(), versions);
		}

		@Override
		public Recipe<?> toRecipe() {
			return new SmeltingRecipe(
				new Recipe.CommonInfo(false),
				new AbstractCookingRecipe.CookingBookInfo(CookingBookCategory.MISC, ""),
				ingredient(this.input),
				this.result.toTemplate(),
				this.experience,
				DEFAULT_COOK_TICKS
			);
		}
	}

	private static String groupOf(JsonObject object) {
		return object.has("group") ? object.get("group").getAsString() : "";
	}

	private static final class Recipes {
		static final Recipes INSTANCE = new Recipes();

		private final List<LegacyRecipe> entries = new ArrayList<>();

		private Recipes() {
			JsonArray data = ItemData.load("recipes-1.11.2.json").getAsJsonObject().getAsJsonArray("");
			for (JsonElement element : data) {
				JsonObject object = element.getAsJsonObject();
				String type = object.get("type").getAsString();
				ProtocolVersionRange versions = ProtocolVersionRange.fromString(object.get("version").getAsString());
				this.entries.add(switch (type) {
					case "shaped" -> ShapedLegacy.from(object, versions);
					case "shapeless" -> ShapelessLegacy.from(object, versions);
					case "smelting" -> SmeltingLegacy.from(object, versions);
					default -> throw new IllegalArgumentException("unknown recipe type " + type);
				});
			}
		}
	}
}
