package sh.rikka.client.ui.serverlist;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.function.Consumer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.components.AbstractSliderButton;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.ServerVersionPin;
import sh.rikka.client.protocol.VersionChoice;
import sh.rikka.client.protocol.VersionResolver;

public final class VersionSlider extends AbstractSliderButton {
	private static final int MARGIN = 6;
	private static final int TITLE_GAP = 8;
	private static final int LABEL_PADDING = 14;
	private static final int PREFERRED_WIDTH = 150;
	private static final int MIN_WIDTH = 64;

	private record Step(String label, @Nullable VersionChoice choice) {
		Component message() {
			return Labels.component("slider", this.label);
		}
	}

	private final List<Step> steps;
	private final Consumer<@Nullable VersionChoice> apply;
	private int index;

	private VersionSlider(int x, int y, int width, List<Step> steps, int index, Consumer<@Nullable VersionChoice> apply) {
		super(x, y, width, DEFAULT_HEIGHT, steps.get(index).message(), positionOf(index, steps.size()));
		this.steps = steps;
		this.index = index;
		this.apply = apply;
	}

	public static VersionSlider forDefault(Screen screen) {
		return place(
			screen,
			steps(List.of()),
			VersionResolver.defaultChoice(),
			Labels.component("slider.tooltip.default"),
			choice -> VersionResolver.setDefaultChoice(Objects.requireNonNull(choice, "choice"))
		);
	}

	public static VersionSlider forServer(Screen screen, ServerData server) {
		ServerVersionPin pin = (ServerVersionPin) server;
		Step inherit = new Step(Labels.of("choice.default", Labels.choice(VersionResolver.defaultChoice())), null);
		return place(screen, steps(List.of(inherit)), pin.rikka$choice(), Labels.component("slider.tooltip.server"), pin::rikka$setChoice);
	}

	private static List<Step> steps(List<Step> leading) {
		List<Step> steps = new ArrayList<>(leading);
		steps.add(new Step(Labels.choice(VersionChoice.AUTO), VersionChoice.AUTO));
		for (ProtocolVersion version : ProtocolTranslator.supportedVersions().reversed()) {
			steps.add(new Step(version.getName(), VersionChoice.fixed(version)));
		}
		return List.copyOf(steps);
	}

	private static VersionSlider place(
		Screen screen,
		List<Step> steps,
		@Nullable VersionChoice current,
		Component tooltip,
		Consumer<@Nullable VersionChoice> apply
	) {
		Font font = Minecraft.getInstance().font;
		int labelWidth = steps.stream().mapToInt(step -> font.width(step.message())).max().orElseThrow() + LABEL_PADDING;
		int room = (screen.width - font.width(screen.getTitle())) / 2 - MARGIN - TITLE_GAP;
		int width = Math.max(MIN_WIDTH, Math.min(Math.max(PREFERRED_WIDTH, labelWidth), room));
		VersionSlider slider = new VersionSlider(screen.width - width - MARGIN, MARGIN, width, steps, indexOf(steps, current), apply);
		slider.setTooltip(Tooltip.create(tooltip));
		return slider;
	}

	private static int indexOf(List<Step> steps, @Nullable VersionChoice current) {
		for (int index = 0; index < steps.size(); index++) {
			if (Objects.equals(steps.get(index).choice(), current)) {
				return index;
			}
		}
		throw new IllegalArgumentException(current + " is not a step of the version slider");
	}

	private static double positionOf(int index, int count) {
		return (double) index / (count - 1);
	}

	@Override
	public boolean keyPressed(KeyEvent event) {
		if (this.canChangeValue && (event.isLeft() || event.isRight())) {
			int target = Math.clamp(this.index + (event.isLeft() ? -1 : 1), 0, this.steps.size() - 1);
			setValue(positionOf(target, this.steps.size()));
			return true;
		}
		return super.keyPressed(event);
	}

	@Override
	protected void applyValue() {
		int chosen = (int) Math.round(this.value * (this.steps.size() - 1));
		this.value = positionOf(chosen, this.steps.size());
		if (chosen != this.index) {
			this.index = chosen;
			this.apply.accept(this.steps.get(chosen).choice());
		}
	}

	@Override
	protected void updateMessage() {
		setMessage(this.steps.get(this.index).message());
	}
}
