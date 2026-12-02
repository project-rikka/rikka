package sh.rikka.client.ui.menu;

import java.util.List;
import os.rikka.View;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.config.Preferences;
import sh.rikka.client.ui.menu.settings.SettingRows;

final class PreferencesPage {
	private final SettingRows rows;

	PreferencesPage(SettingRows rows) {
		this.rows = rows;
	}

	void view(View view) {
		Preferences preferences = RikkaClient.preferences();
		Heading.view(view, Labels.of("preferences.keys"));
		this.rows.grid(view, List.of(preferences.menuKey(), preferences.hudEditorKey()));
		Heading.view(view, Labels.of("preferences.music"));
		this.rows.grid(view, List.of(preferences.musicPlayKey(), preferences.musicNextKey(), preferences.musicPreviousKey()));
	}
}
