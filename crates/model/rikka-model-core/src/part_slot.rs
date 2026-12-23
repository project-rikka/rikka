use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PartSlot {
    Top,
    Bottom,
    InnerTop,
    InnerBottom,
    Gloves,
    Legwear,
    Shoes,
    Accessories,
    Body,
    Face,
    Hair,
    Other,
}

impl PartSlot {
    pub const ALL: [PartSlot; 12] = [
        Self::Top,
        Self::Bottom,
        Self::InnerTop,
        Self::InnerBottom,
        Self::Gloves,
        Self::Legwear,
        Self::Shoes,
        Self::Accessories,
        Self::Body,
        Self::Face,
        Self::Hair,
        Self::Other,
    ];

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::InnerTop => "inner-top",
            Self::InnerBottom => "inner-bottom",
            Self::Gloves => "gloves",
            Self::Legwear => "legwear",
            Self::Shoes => "shoes",
            Self::Accessories => "accessories",
            Self::Body => "body",
            Self::Face => "face",
            Self::Hair => "hair",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<PartSlot> {
        Self::ALL.into_iter().find(|slot| slot.id() == id)
    }

    #[must_use]
    pub fn is_garment(self) -> bool {
        !self.is_figure() && self != Self::Other
    }

    #[must_use]
    pub fn is_figure(self) -> bool {
        matches!(self, Self::Body | Self::Face | Self::Hair)
    }

    #[must_use]
    pub fn guess<'a>(names: impl IntoIterator<Item = &'a str>) -> PartSlot {
        names
            .into_iter()
            .map(classify)
            .find(|slot| *slot != Self::Other)
            .unwrap_or(Self::Other)
    }
}

struct Rule {
    slot: PartSlot,
    words: &'static [&'static str],
    tokens: &'static [&'static str],
    unless: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        slot: PartSlot::InnerTop,
        words: &[
            "ブラジャー",
            "ブラ",
            "スポブラ",
            "下着上",
            "下着_上",
            "肌着",
            "インナー",
            "キャミ",
            "水着",
            "胸罩",
            "文胸",
            "内衣",
            "泳衣",
        ],
        tokens: &[
            "bra",
            "brassiere",
            "camisole",
            "cami",
            "inner",
            "innerwear",
            "undershirt",
            "swimsuit",
            "bikini",
        ],
        unless: &["ブラウス", "ブランケット", "ブラック", "ブランド"],
    },
    Rule {
        slot: PartSlot::InnerBottom,
        words: &["ショーツ", "パンツ", "ぱんつ", "パンティ", "下着", "内裤"],
        tokens: &[
            "panties",
            "panty",
            "pantie",
            "underwear",
            "underpants",
            "brief",
            "knickers",
            "thong",
        ],
        unless: &[
            "ショートパンツ",
            "ホットパンツ",
            "ハーフパンツ",
            "カーゴパンツ",
        ],
    },
    Rule {
        slot: PartSlot::Gloves,
        words: &["手袋", "てぶくろ", "グローブ", "アームカバー", "手套"],
        tokens: &["glove", "mitten", "gauntlet"],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Legwear,
        words: &[
            "靴下",
            "くつした",
            "ソックス",
            "ニーソ",
            "ニーハイ",
            "タイツ",
            "ストッキング",
            "パンスト",
            "レギンス",
            "袜",
        ],
        tokens: &[
            "sock",
            "kneesock",
            "stocking",
            "tights",
            "pantyhose",
            "legging",
            "thighhigh",
            "legwear",
        ],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Shoes,
        words: &[
            "靴",
            "くつ",
            "シューズ",
            "ブーツ",
            "ローファー",
            "サンダル",
            "スニーカー",
            "ヒール",
            "パンプス",
            "鞋",
        ],
        tokens: &[
            "shoe", "boot", "sneaker", "loafer", "sandal", "heel", "footwear", "pumps",
        ],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Bottom,
        words: &[
            "スカート",
            "ズボン",
            "ショートパンツ",
            "ホットパンツ",
            "ハーフパンツ",
            "カーゴパンツ",
            "キュロット",
            "ボトムス",
            "ジーンズ",
            "袴",
            "裙",
            "裤",
        ],
        tokens: &[
            "skirt", "pants", "trousers", "shorts", "jeans", "bottom", "culottes", "hakama",
        ],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Top,
        words: &[
            "シャツ",
            "ブラウス",
            "上着",
            "ジャケット",
            "コート",
            "セーター",
            "ニット",
            "パーカー",
            "カーディガン",
            "ベスト",
            "制服",
            "セーラー",
            "体操服",
            "ワンピース",
            "ドレス",
            "トップス",
            "着物",
            "浴衣",
            "羽織",
            "ケープ",
            "マント",
            "襟",
            "袖",
            "上衣",
            "外套",
            "连衣裙",
        ],
        tokens: &[
            "shirt", "tshirt", "blouse", "jacket", "coat", "sweater", "hoodie", "parka",
            "cardigan", "vest", "top", "tops", "uniform", "sailor", "dress", "onepiece", "kimono",
            "yukata", "collar", "sleeve", "cape", "cloak", "mantle", "suit",
        ],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Accessories,
        words: &[
            "リボン",
            "帽子",
            "ハット",
            "キャップ",
            "眼鏡",
            "メガネ",
            "めがね",
            "ネックレス",
            "イヤリング",
            "ピアス",
            "髪飾",
            "髪留",
            "ヘアピン",
            "ヘアバンド",
            "カチューシャ",
            "ヘッドドレス",
            "ティアラ",
            "アクセ",
            "ネクタイ",
            "チョーカー",
            "ブレスレット",
            "腕輪",
            "首輪",
            "指輪",
            "ベルト",
            "バッグ",
            "鞄",
            "マフラー",
            "スカーフ",
            "翼",
            "羽",
            "飾",
            "装飾",
            "帽",
            "饰",
            "眼镜",
            "项链",
            "耳环",
            "腰带",
        ],
        tokens: &[
            "ribbon",
            "hat",
            "cap",
            "glasses",
            "eyeglasses",
            "spectacles",
            "necklace",
            "earring",
            "piercing",
            "hairpin",
            "hairclip",
            "headband",
            "headdress",
            "tiara",
            "crown",
            "accessory",
            "accessories",
            "acc",
            "acce",
            "tie",
            "necktie",
            "choker",
            "bracelet",
            "ring",
            "belt",
            "bag",
            "scarf",
            "muffler",
            "wing",
            "jewel",
            "jewelry",
            "ornament",
            "pendant",
            "brooch",
        ],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Top,
        words: &["服", "衣装", "衣"],
        tokens: &["cloth", "clothes", "clothing", "costume", "outfit"],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Hair,
        words: &["髪", "头发", "发"],
        tokens: &["hair", "bangs"],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Face,
        words: &[
            "顔",
            "目",
            "瞳",
            "眉",
            "まゆ",
            "睫",
            "まつげ",
            "口",
            "歯",
            "舌",
            "頬",
            "ハイライト",
            "表情",
            "脸",
            "眼",
        ],
        tokens: &[
            "face",
            "facial",
            "eye",
            "eyeball",
            "eyewhite",
            "eyeline",
            "iris",
            "pupil",
            "eyelash",
            "lash",
            "brow",
            "eyebrow",
            "mouth",
            "teeth",
            "tooth",
            "tongue",
            "highlight",
            "cheek",
        ],
        unless: &[],
    },
    Rule {
        slot: PartSlot::Body,
        words: &["肌", "体", "爪", "耳", "鼻", "頭", "皮肤", "身体"],
        tokens: &["skin", "body", "nail", "ear", "nose", "head"],
        unless: &[],
    },
];

fn classify(name: &str) -> PartSlot {
    let folded = fold_width(name);
    let lowered = folded.to_lowercase();
    let tokens = tokens(&folded);
    RULES
        .iter()
        .find(|rule| rule.matches(&lowered, &tokens))
        .map_or(PartSlot::Other, |rule| rule.slot)
}

impl Rule {
    fn matches(&self, lowered: &str, tokens: &[String]) -> bool {
        let mut text = lowered.to_owned();
        for exception in self.unless {
            text = text.replace(exception, " ");
        }
        self.words.iter().any(|word| text.contains(word))
            || tokens.iter().any(|token| {
                self.tokens.iter().any(|word| {
                    token == word
                        || token
                            .strip_prefix(word)
                            .is_some_and(|rest| rest == "s" || rest == "es")
                })
            })
    }
}

fn fold_width(name: &str) -> String {
    name.chars()
        .map(|character| match character {
            '\u{FF01}'..='\u{FF5E}' => {
                char::from_u32(character as u32 - 0xFEE0).unwrap_or(character)
            }
            '\u{3000}' => ' ',
            _ => character,
        })
        .collect()
}

fn tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut previous: Option<char> = None;
    for character in name.chars() {
        if !character.is_ascii_alphanumeric() {
            flush(&mut current, &mut tokens);
            previous = None;
            continue;
        }
        let breaks = previous.is_some_and(|before| {
            (before.is_ascii_lowercase() && character.is_ascii_uppercase())
                || (before.is_ascii_digit() != character.is_ascii_digit())
        });
        if breaks {
            flush(&mut current, &mut tokens);
        }
        current.push(character.to_ascii_lowercase());
        previous = Some(character);
    }
    flush(&mut current, &mut tokens);
    tokens
}

fn flush(current: &mut String, tokens: &mut Vec<String>) {
    if !current.is_empty() {
        tokens.push(std::mem::take(current));
    }
}
