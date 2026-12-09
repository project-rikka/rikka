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
      "index",
      "requirements",
      "installation/new-system",
      "installation/existing-nixos",
    ],
  },
  {
    label: "Configuration",
    translations: { ja: "設定", "zh-CN": "配置" },
    items: [
      "configuration/nixpkgs",
      "configuration/apps",
      "configuration/location",
      "configuration/managed-options",
      "configuration/conflicts",
    ],
  },
  {
    label: "Hardware and input",
    translations: { ja: "ハードウェアと入力", "zh-CN": "硬件与输入" },
    items: ["hardware/graphics", "hardware/input-methods"],
  },
  {
    label: "Maintenance",
    translations: { ja: "メンテナンス", "zh-CN": "维护" },
    items: ["maintenance/updating", "maintenance/uninstalling"],
  },
  {
    label: "Reference",
    translations: { ja: "リファレンス", "zh-CN": "参考" },
    items: ["reference/troubleshooting", "reference/options"],
  },
];
