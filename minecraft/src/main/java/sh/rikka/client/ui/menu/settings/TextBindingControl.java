package sh.rikka.client.ui.menu.settings;

import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.UnaryOperator;
import os.rikka.Align;
import os.rikka.ButtonVariant;
import os.rikka.Rikka;
import os.rikka.SizeClass;
import os.rikka.TextDocument;
import os.rikka.TextRole;
import os.rikka.TextTone;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.core.setting.Setting;
import sh.rikka.client.core.setting.TextBinding;
import sh.rikka.client.core.setting.TextBindingListSetting;
import sh.rikka.client.ui.menu.Labels;

final class TextBindingControl implements AutoCloseable {
	private final KeyCapture capture;
	private final Map<Setting<?, ?>, List<Row>> rows = new IdentityHashMap<>();
	private long nextRow;

	TextBindingControl(KeyCapture capture) {
		this.capture = capture;
	}

	void view(View view, TextBindingListSetting setting) {
		List<Row> shown = rows(setting);
		List<TextBinding> entries = setting.get();
		view.column(() -> {
				for (int index = 0; index < entries.size(); index++) {
					entry(view, setting, shown, index, entries.get(index));
				}
				view.button(Labels.of("binding.add"))
					.buttonStyle(ButtonVariant.SECONDARY)
					.onPress(context -> add(setting, shown));
				view.text(Labels.of("binding.hint")).textStyle(TextRole.CAPTION).tone(TextTone.MUTED);
			})
			.gap(Rikka.SPACE_TIGHT)
			.fillWidth();
	}

	private void entry(View view, TextBindingListSetting setting, List<Row> shown, int index, TextBinding binding) {
		Row row = shown.get(index);
		boolean capturing = this.capture.captures(row);
		view.column(() -> {
				view.textField(row.document)
					.placeholder(Labels.of("binding.placeholder"))
					.maxLength(TextBinding.MAX_LENGTH)
					.fillWidth()
					.onChange(context -> update(setting, shown, row, current -> current.withText(row.document.getText())));
				view.row(() -> {
						view.toggle(binding.enabled())
							.tooltip(Labels.of("binding.enabled"))
							.onToggle((context, on) -> update(setting, shown, row, current -> current.withEnabled(on)));
						view.button(capturing ? Labels.of("key.press") : binding.isBound() ? binding.keyName() : Labels.of("key.none"))
							.buttonStyle(capturing ? ButtonVariant.PRIMARY : ButtonVariant.SECONDARY)
							.grow(1.0F)
							.onPress(context -> this.capture.toggle(row, (key, held) -> update(setting, shown, row, current -> current.withKey(key, held))));
						view.iconButton("arrow_upward")
							.controlSize(SizeClass.SMALL)
							.tooltip(Labels.of("binding.up"))
							.enabled(index > 0)
							.onPress(context -> move(setting, shown, index, index - 1));
						view.iconButton("arrow_downward")
							.controlSize(SizeClass.SMALL)
							.tooltip(Labels.of("binding.down"))
							.enabled(index < shown.size() - 1)
							.onPress(context -> move(setting, shown, index, index + 1));
						view.iconButton("close")
							.controlSize(SizeClass.SMALL)
							.tooltip(Labels.of("list.remove"))
							.onPress(context -> remove(setting, shown, index));
					})
					.gap(Rikka.SPACE_SNUG)
					.alignItems(Align.CENTER)
					.fillWidth();
			})
			.gap(Rikka.SPACE_SNUG)
			.fillWidth()
			.key("binding:" + row.id)
			.transition(TransitionStyle.FADE_SCALE)
			.glide();
	}

	private void add(TextBindingListSetting setting, List<Row> shown) {
		shown.add(new Row(this.nextRow++, new TextDocument("")));
		setting.add(TextBinding.blank());
	}

	private static void update(TextBindingListSetting setting, List<Row> shown, Row row, UnaryOperator<TextBinding> change) {
		int index = shown.indexOf(row);
		setting.replace(index, change.apply(setting.get().get(index)));
	}

	private void move(TextBindingListSetting setting, List<Row> shown, int from, int to) {
		shown.add(to, shown.remove(from));
		setting.move(from, to);
	}

	private void remove(TextBindingListSetting setting, List<Row> shown, int index) {
		Row removed = shown.remove(index);
		this.capture.cancel();
		removed.document.close();
		setting.remove(index);
	}

	private List<Row> rows(TextBindingListSetting setting) {
		List<Row> shown = this.rows.computeIfAbsent(setting, ignored -> new ArrayList<>());
		List<TextBinding> entries = setting.get();
		boolean aligned = shown.size() == entries.size();
		for (int index = 0; aligned && index < shown.size(); index++) {
			aligned = shown.get(index).document.getText().equals(entries.get(index).text());
		}
		if (!aligned) {
			forget(setting);
			shown = new ArrayList<>();
			for (TextBinding entry : entries) {
				shown.add(new Row(this.nextRow++, new TextDocument(entry.text())));
			}
			this.rows.put(setting, shown);
		}
		return shown;
	}

	void forget(Setting<?, ?> setting) {
		List<Row> dropped = this.rows.remove(setting);
		if (dropped != null) {
			for (Row row : dropped) {
				row.document.close();
			}
		}
	}

	@Override
	public void close() {
		for (List<Row> shown : this.rows.values()) {
			for (Row row : shown) {
				row.document.close();
			}
		}
		this.rows.clear();
	}

	private record Row(long id, TextDocument document) {
	}
}
