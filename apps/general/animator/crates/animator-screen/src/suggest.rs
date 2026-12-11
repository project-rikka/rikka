#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceRole {
    Screen,
    Lens,
}

struct Words {
    role: SurfaceRole,
    tokens: &'static [&'static str],
    inside: &'static [&'static str],
}

const WORDS: [Words; 2] = [
    Words {
        role: SurfaceRole::Screen,
        tokens: &["screen", "display", "monitor", "lcd", "panel"],
        inside: &[
            "画面",
            "スクリーン",
            "ディスプレイ",
            "モニター",
            "モニタ",
            "液晶",
            "屏幕",
            "显示屏",
            "螢幕",
        ],
    },
    Words {
        role: SurfaceRole::Lens,
        tokens: &["lens", "camera", "cam"],
        inside: &["レンズ", "カメラ", "镜头", "鏡頭", "相机"],
    },
];

impl SurfaceRole {
    #[must_use]
    pub fn guess(name: &str) -> Option<SurfaceRole> {
        let tokens = tokens(name);
        WORDS
            .iter()
            .find(|words| {
                words.inside.iter().any(|word| name.contains(word))
                    || tokens.iter().any(|token| {
                        let single = token.strip_suffix("es").filter(|_| token.ends_with("ses"));
                        let single = single.or_else(|| token.strip_suffix('s'));
                        words
                            .tokens
                            .iter()
                            .any(|word| token == word || single == Some(word))
                    })
            })
            .map(|words| words.role)
    }
}

fn tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut lower_before = false;
    for character in name.chars() {
        if !character.is_ascii_alphabetic() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            lower_before = false;
            continue;
        }
        if character.is_ascii_uppercase() && lower_before && !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
        lower_before = character.is_ascii_lowercase();
        current.push(character.to_ascii_lowercase());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}
