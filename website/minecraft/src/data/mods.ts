import { describedMods, translated } from "./client";

export const CATEGORIES = ["hud", "visual", "mechanic", "utility"] as const;

export type Category = (typeof CATEGORIES)[number];

interface Declared {
  readonly id: string;
  readonly category: Category;
  readonly icon: string;
}

const DECLARED: readonly Declared[] = [
  { id: "old_animations", category: "visual", icon: "swords" },
  { id: "skin_layers", category: "visual", icon: "view_in_ar" },
  { id: "force_main_hand", category: "visual", icon: "front_hand" },
  { id: "fullbright", category: "visual", icon: "lightbulb" },
  { id: "time_changer", category: "visual", icon: "routine" },
  { id: "weather_changer", category: "visual", icon: "partly_cloudy_day" },
  { id: "color_saturation", category: "visual", icon: "palette" },
  { id: "motion_blur", category: "visual", icon: "motion_blur" },
  { id: "crosshair", category: "visual", icon: "point_scan" },
  { id: "hit_color", category: "visual", icon: "colorize" },
  { id: "target_indicator", category: "visual", icon: "adjust" },
  { id: "tnt_timer", category: "visual", icon: "bomb" },
  { id: "chunk_borders", category: "visual", icon: "grid_4x4" },
  { id: "block_overlay", category: "visual", icon: "highlight_alt" },
  { id: "hitboxes", category: "visual", icon: "frame_inspect" },
  { id: "damage_tint", category: "visual", icon: "vignette" },
  { id: "shiny_pots", category: "visual", icon: "experiment" },
  { id: "item_physics", category: "visual", icon: "deployed_code" },
  { id: "items_2d", category: "visual", icon: "layers" },
  { id: "particles", category: "visual", icon: "flare" },
  { id: "blood_particle", category: "visual", icon: "bloodtype" },
  { id: "projectile_trail", category: "visual", icon: "trail_length" },
  { id: "free_look", category: "utility", icon: "360" },
  { id: "tap_look", category: "utility", icon: "touch_app" },
  { id: "zoom", category: "utility", icon: "zoom_in" },
  { id: "fov_changer", category: "visual", icon: "panorama_horizontal" },
  { id: "hurt_cam", category: "visual", icon: "vibration" },
  { id: "chat", category: "utility", icon: "forum" },
  { id: "auto_text", category: "utility", icon: "quick_phrases" },
  { id: "chat_translate", category: "utility", icon: "translate" },
  { id: "hit_delay_fix", category: "mechanic", icon: "timer_off" },
  {
    id: "no_jump_delay",
    category: "mechanic",
    icon: "keyboard_double_arrow_up",
  },
  { id: "snap_tap", category: "mechanic", icon: "keyboard_keys" },
  { id: "toggle_sprint_sneak", category: "mechanic", icon: "sprint" },
  { id: "quick_switch", category: "utility", icon: "swap_horiz" },
  { id: "scrollable_tooltips", category: "utility", icon: "swap_vert" },
  { id: "shulker_preview", category: "utility", icon: "deployed_code" },
  { id: "streamer_mode", category: "utility", icon: "shield_person" },
  { id: "boost", category: "utility", icon: "bolt" },
  { id: "fps_display", category: "hud", icon: "monitor" },
  { id: "ping_display", category: "hud", icon: "signal_cellular_alt" },
  { id: "cps_display", category: "hud", icon: "mouse" },
  { id: "reach_display", category: "hud", icon: "social_distance" },
  { id: "combo_counter", category: "hud", icon: "local_fire_department" },
  { id: "speedometer", category: "hud", icon: "speed" },
  {
    id: "jump_reset_indicator",
    category: "hud",
    icon: "keyboard_double_arrow_up",
  },
  { id: "coords", category: "hud", icon: "explore" },
  { id: "clock", category: "hud", icon: "schedule" },
  { id: "day_counter", category: "hud", icon: "today" },
  { id: "weather_display", category: "hud", icon: "cloud_off" },
  { id: "player_counter", category: "hud", icon: "group" },
  { id: "server_address", category: "hud", icon: "dns" },
  { id: "stopwatch", category: "hud", icon: "timer" },
  { id: "memory_usage", category: "hud", icon: "memory" },
  { id: "game_mode_display", category: "hud", icon: "sports_esports" },
  { id: "name_display", category: "hud", icon: "person" },
  { id: "vitals", category: "hud", icon: "favorite" },
  { id: "potion_status", category: "hud", icon: "science" },
  { id: "minimap", category: "hud", icon: "explore" },
  { id: "rearview", category: "hud", icon: "camera_rear" },
  { id: "keystrokes", category: "hud", icon: "keyboard" },
  { id: "mouse_strokes", category: "hud", icon: "trackpad_input" },
  { id: "target_info", category: "hud", icon: "person_search" },
  { id: "inventory_display", category: "hud", icon: "inventory_2" },
  { id: "armor_status", category: "hud", icon: "shield" },
  { id: "pack_display", category: "hud", icon: "folder_zip" },
  { id: "music_info", category: "hud", icon: "music_note" },
  { id: "compass", category: "hud", icon: "explore" },
  { id: "sound_subtitles", category: "hud", icon: "subtitles" },
  { id: "appleskin", category: "hud", icon: "nutrition" },
  { id: "item_counter", category: "hud", icon: "inventory_2" },
  { id: "potion_counter", category: "hud", icon: "science" },
  { id: "totem_counter", category: "hud", icon: "emergency" },
  { id: "item_tracker", category: "hud", icon: "swap_horiz" },
  { id: "container_peek", category: "hud", icon: "pageview" },
];

const SHOWN_ENABLED: ReadonlySet<string> = new Set([
  "skin_layers",
  "boost",
  "clock",
]);

export interface Mod {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly category: Category;
  readonly icon: string;
  readonly shownEnabled: boolean;
}

function checkedAgainstClient(declared: readonly Declared[]) {
  const listed = new Set(declared.map((mod) => mod.id));
  const unlisted = [...describedMods].filter((id) => !listed.has(id));
  const unknown = [...listed].filter((id) => !describedMods.has(id));
  if (unlisted.length > 0 || unknown.length > 0) {
    throw new Error(
      `mods: the site and the client's mods differ (missing: ${unlisted.join(", ") || "none"}; not in the client: ${unknown.join(", ") || "none"})`,
    );
  }
  if (listed.size !== declared.length) {
    throw new Error("mods: a mod is listed twice");
  }
}

checkedAgainstClient(DECLARED);

const byName = new Intl.Collator("en", { sensitivity: "base", numeric: true });

export const mods: readonly Mod[] = DECLARED.map((mod) => ({
  ...mod,
  name: translated(`rikka.mod.${mod.id}`),
  description: translated(`rikka.mod.${mod.id}.description`),
  shownEnabled: SHOWN_ENABLED.has(mod.id),
})).sort((a, b) => byName.compare(a.name, b.name));

export function categoryName(category: Category): string {
  return translated(`rikka.category.${category}`);
}
