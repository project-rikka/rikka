package sh.rikka.client.fidelity.visual;

import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;

public final class LegacyTeamName {
	private LegacyTeamName() {
	}

	public static MutableComponent format(Component prefix, Component name, Component suffix) {
		Component styledName = inherit(name, lastStyle(prefix));
		return Component.empty().append(prefix).append(styledName).append(inherit(suffix, lastStyle(styledName)));
	}

	private static Style lastStyle(Component component) {
		for (int i = component.getSiblings().size() - 1; i >= 0; i--) {
			Style style = component.getSiblings().get(i).getStyle();
			if (style != Style.EMPTY) {
				return style;
			}
		}

		return component.getStyle();
	}

	private static Component inherit(Component component, Style style) {
		return component.getStyle() != Style.EMPTY ? component : component.copy().withStyle(style);
	}
}
