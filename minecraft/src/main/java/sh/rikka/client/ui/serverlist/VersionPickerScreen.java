package sh.rikka.client.ui.serverlist;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.function.Consumer;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import os.rikka.Align;
import os.rikka.Color;
import os.rikka.ColorRole;
import os.rikka.FontWeight;
import os.rikka.Justification;
import os.rikka.Rikka;
import os.rikka.TextRole;
import os.rikka.TextTone;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.ServerVersionPin;
import sh.rikka.client.protocol.VersionChoice;
import sh.rikka.client.protocol.VersionResolver;
import sh.rikka.client.ui.RikkaScreen;
import sh.rikka.client.ui.style.Colors;

public final class VersionPickerScreen extends RikkaScreen {
	private static final float PANEL_WIDTH = 380.0F;
	private static final float PANEL_MAX_HEIGHT = 560.0F;
	private static final float MARGIN = Rikka.SPACE_WIDE;
	private static final float BORDER_ALPHA = 0.4F;
	private static final String ICON_DEFAULT = "tune";
	private static final String ICON_AUTO = "auto_awesome";
	private static final String ICON_NATIVE = "check";
	private static final String ICON_OLDER = "history";

	private record Option(String label, String icon, @Nullable VersionChoice choice) {
	}

	private final Screen parent;
	private final String description;
	private final List<Option> options;
	private final int selected;
	private final Consumer<@Nullable VersionChoice> apply;

	private VersionPickerScreen(
		Screen parent,
		Component heading,
		String description,
		List<Option> options,
		@Nullable VersionChoice current,
		Consumer<@Nullable VersionChoice> apply
	) {
		super(heading);
		this.parent = parent;
		this.description = description;
		this.options = options;
		this.selected = indexOf(options, current);
		this.apply = apply;
	}

	public static VersionPickerScreen forDefault(Screen parent) {
		return new VersionPickerScreen(
			parent,
			Labels.component("title.default"),
			Labels.of("description.default"),
			options(false),
			VersionResolver.defaultChoice(),
			choice -> VersionResolver.setDefaultChoice(Objects.requireNonNull(choice, "choice"))
		);
	}

	public static VersionPickerScreen forServer(Screen parent, ServerData server) {
		ServerVersionPin pin = (ServerVersionPin) server;
		return new VersionPickerScreen(
			parent,
			Labels.component("title.server"),
			Labels.of("description.server"),
			options(true),
			pin.rikka$choice(),
			pin::rikka$setChoice
		);
	}

	private static List<Option> options(boolean withDefault) {
		List<Option> options = new ArrayList<>();
		if (withDefault) {
			String name = Labels.choice(VersionResolver.defaultChoice());
			options.add(new Option(Labels.of("entry.default", name), ICON_DEFAULT, null));
		}
		options.add(new Option(Labels.of("entry.auto"), ICON_AUTO, VersionChoice.AUTO));
		for (ProtocolVersion version : ProtocolTranslator.supportedVersions()) {
			boolean isNative = version == ProtocolTranslator.NATIVE;
			String label = isNative ? Labels.of("entry.native", version.getName()) : version.getName();
			options.add(new Option(label, isNative ? ICON_NATIVE : ICON_OLDER, VersionChoice.fixed(version)));
		}
		return List.copyOf(options);
	}

	private static int indexOf(List<Option> options, @Nullable VersionChoice current) {
		for (int index = 0; index < options.size(); index++) {
			if (Objects.equals(options.get(index).choice(), current)) {
				return index;
			}
		}
		throw new IllegalArgumentException(current + " is not a choice of the picker");
	}

	@Override
	protected void view(View view) {
		if (view.isLeaving()) {
			return;
		}
		float width = Math.clamp(surfaceWidth() - MARGIN * 2.0F, 0.0F, PANEL_WIDTH);
		float height = Math.clamp(surfaceHeight() - MARGIN * 2.0F, 0.0F, PANEL_MAX_HEIGHT);
		view.scrim();
		view.column(() -> panel(view, width, height))
			.fillWidth()
			.fillHeight()
			.alignItems(Align.CENTER)
			.justify(Justification.CENTER)
			.transition(TransitionStyle.FADE_SCALE);
	}

	private void panel(View view, float width, float height) {
		Color background = view.paletteColor(ColorRole.BACKGROUND);
		view.box(() -> view.column(() -> {
					header(view);
					view.divider();
					choices(view);
				})
				.width(width)
				.height(height))
			.background(background)
			.border(1.0F, Colors.withAlpha(view.paletteColor(ColorRole.OUTLINE), BORDER_ALPHA))
			.cornerRadius(Rikka.CORNER_WINDOW)
			.clipContent()
			.width(width)
			.height(height);
	}

	private void header(View view) {
		view.row(() -> {
				view.column(() -> {
						view.text(getTitle().getString()).textStyle(TextRole.HEADING).textWeight(FontWeight.BOLD).textNoWrap();
						view.text(this.description).textStyle(TextRole.CAPTION).tone(TextTone.MUTED);
					})
					.gap(Rikka.SPACE_HAIR)
					.grow(1.0F)
					.shrink(1.0F);
				view.iconButton("close")
					.tooltip(Labels.of("close"))
					.onPress(context -> onClose());
			})
			.gap(Rikka.SPACE_SNUG)
			.alignItems(Align.CENTER)
			.padding(Rikka.SPACE_ROOMY)
			.fillWidth();
	}

	private void choices(View view) {
		view.navList(this.selected, () -> {
				for (Option option : this.options) {
					view.navItem(option.label()).leadingIcon(option.icon());
				}
			})
			.grow(1.0F)
			.shrink(1.0F)
			.fillWidth()
			.onSelect((context, index) -> choose(index));
	}

	private void choose(int index) {
		if (index != this.selected) {
			this.apply.accept(this.options.get(index).choice());
		}
		leaveTo(this.parent);
	}

	@Override
	public void onClose() {
		leaveTo(this.parent);
	}
}
