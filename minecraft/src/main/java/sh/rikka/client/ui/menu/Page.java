package sh.rikka.client.ui.menu;

import sh.rikka.client.core.mod.Mod;

public sealed interface Page {
	record Mods() implements Page {
	}

	record ModSettings(Mod mod) implements Page {
	}

	record Music() implements Page {
	}

	record Profiles() implements Page {
	}

	record Themes() implements Page {
	}

	record Hud() implements Page {
	}

	record Preferences() implements Page {
	}
}
