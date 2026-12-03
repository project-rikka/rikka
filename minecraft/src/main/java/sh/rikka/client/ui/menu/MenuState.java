package sh.rikka.client.ui.menu;

import java.text.Collator;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.stream.Stream;
import org.jspecify.annotations.Nullable;
import os.rikka.TextDocument;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.HudKind;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.service.music.Track;

public final class MenuState {
	private final Comparator<Mod> modOrder = modOrder();
	private final List<Page> history = new ArrayList<>(List.of(new Page.Mods()));
	private final TextDocument search = new TextDocument("");
	private final TextDocument musicSearch = new TextDocument("");
	private int position;
	private Optional<Category> category = Optional.empty();
	private @Nullable TrackFilter trackFilter;
	private HudKind hudKind = HudKind.RIKKA;

	private record TrackFilter(String query, List<Track> source, List<Track> shown) {
	}

	public Page page() {
		return this.history.get(this.position);
	}

	public void open(Page page) {
		if (page.equals(page())) {
			return;
		}
		this.history.subList(this.position + 1, this.history.size()).clear();
		this.history.add(page);
		this.position++;
	}

	public boolean canGoBack() {
		return this.position > 0;
	}

	public boolean canGoForward() {
		return this.position < this.history.size() - 1;
	}

	public void back() {
		if (canGoBack()) {
			this.position--;
		}
	}

	public void forward() {
		if (canGoForward()) {
			this.position++;
		}
	}

	public HudKind hudKind() {
		return this.hudKind;
	}

	public void setHudKind(HudKind kind) {
		this.hudKind = kind;
	}

	public Optional<Category> category() {
		return this.category;
	}

	public void filter(Optional<Category> category) {
		this.category = category;
	}

	public TextDocument search() {
		return this.search;
	}

	public List<Mod> shown(List<Mod> mods) {
		String query = this.search.getText().strip().toLowerCase(Locale.ROOT);
		Stream<Mod> shown = mods.stream().filter(mod -> this.category.isEmpty() || mod.category() == this.category.get());
		if (query.isEmpty()) {
			return shown.sorted(this.modOrder).toList();
		}
		return shown.filter(mod -> matches(mod, query)).toList();
	}

	private static Comparator<Mod> modOrder() {
		Collator collator = Collator.getInstance();
		collator.setStrength(Collator.SECONDARY);
		return Comparator.comparing((Mod mod) -> mod.name().getString(), collator).thenComparing(Mod::id);
	}

	private static boolean matches(Mod mod, String query) {
		return mod.name().getString().toLowerCase(Locale.ROOT).contains(query)
			|| mod.description().getString().toLowerCase(Locale.ROOT).contains(query)
			|| mod.id().contains(query);
	}

	public TextDocument musicSearch() {
		return this.musicSearch;
	}

	public List<Track> shownTracks(List<Track> tracks) {
		String query = this.musicSearch.getText().strip().toLowerCase(Locale.ROOT);
		TrackFilter filtered = this.trackFilter;
		if (filtered == null || filtered.source() != tracks || !filtered.query().equals(query)) {
			List<Track> shown = query.isEmpty() ? tracks : tracks.stream().filter(track -> matches(track, query)).toList();
			filtered = new TrackFilter(query, tracks, shown);
			this.trackFilter = filtered;
		}
		return filtered.shown();
	}

	private static boolean matches(Track track, String query) {
		return track.title().toLowerCase(Locale.ROOT).contains(query)
			|| track.artist().toLowerCase(Locale.ROOT).contains(query)
			|| track.album().toLowerCase(Locale.ROOT).contains(query);
	}
}
