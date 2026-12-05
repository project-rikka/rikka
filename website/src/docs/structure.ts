export const locales = {
  root: { label: "English", lang: "en" },
  ja: { label: "日本語", lang: "ja" },
  "zh-cn": { label: "简体中文", lang: "zh-CN" },
};

export const sidebar = [
  {
    label: "Getting started",
    translations: { ja: "はじめに", "zh-CN": "入门" },
    items: [
      "docs",
      "docs/requirements",
      "docs/installation/new-system",
      "docs/installation/existing-nixos",
    ],
  },
  {
    label: "Configuration",
    translations: { ja: "設定", "zh-CN": "配置" },
    items: [
      "docs/configuration/nixpkgs",
      "docs/configuration/apps",
      "docs/configuration/location",
      "docs/configuration/managed-options",
      "docs/configuration/conflicts",
    ],
  },
  {
    label: "Hardware and input",
    translations: { ja: "ハードウェアと入力", "zh-CN": "硬件与输入" },
    items: ["docs/hardware/graphics", "docs/hardware/input-methods"],
  },
  {
    label: "Maintenance",
    translations: { ja: "メンテナンス", "zh-CN": "维护" },
    items: ["docs/maintenance/updating", "docs/maintenance/uninstalling"],
  },
  {
    label: "Reference",
    translations: { ja: "リファレンス", "zh-CN": "参考" },
    items: ["docs/reference/troubleshooting", "docs/reference/options"],
  },
];
