use windows_prefix::DllMode;

use crate::dependency::{
    Architecture, Category, Data, Dependency, DllOverride, Download, Executable, Extract, Folder,
    FontReplacement, LegacyWindows, Member, Register, RegistryValue, RunInstaller, Source, Step,
};

const MSI_SUCCESS: &[u32] = &[0, 1641, 3010];

const BURN_SUCCESS: &[u32] = &[0, 1638, 1641, 3010];

const EXIT_SUCCESS: &[u32] = &[0];

const MSI_QUIET: &[&str] = &["/q"];

const BURN_QUIET: &[&str] = &["/install", "/quiet", "/norestart"];

const TRUETYPE_FONTS: &[Member] = &[Member::matching("*.ttf")];

const BUILTIN_FUSION: &[DllOverride] = &[DllOverride {
    name: "fusion",
    mode: DllMode::Builtin,
}];

const fn run(
    file: &'static str,
    arguments: &'static [&'static str],
    success: &'static [u32],
) -> Step {
    Step::RunInstaller(RunInstaller {
        program: Executable::Downloaded(file),
        arguments,
        success,
        dll_overrides: &[],
    })
}

const fn native_builtin(dlls: &'static [&'static str]) -> Step {
    Step::DllOverrides {
        dlls,
        mode: DllMode::NativeBuiltin,
    }
}

const fn font_cabinet(
    file_name: &'static str,
    url: &'static str,
    sha256: &'static str,
    size: u64,
) -> [Step; 2] {
    [
        Step::Download(Download {
            url,
            sha256,
            size,
            file_name,
        }),
        Step::Extract(Extract {
            from: Source::File(file_name),
            members: TRUETYPE_FONTS,
            into: Folder::Fonts,
        }),
    ]
}

const fn replace(alias: &'static str, font: &'static str) -> FontReplacement {
    FontReplacement { alias, font }
}

const ANDALE: [Step; 2] = font_cabinet(
    "andale32.exe",
    "https://downloads.sourceforge.net/corefonts/andale32.exe",
    "0524fe42951adc3a7eb870e32f0920313c71f170c859b5f770d82b4ee111e970",
    198_384,
);
const ARIAL: [Step; 2] = font_cabinet(
    "arial32.exe",
    "https://downloads.sourceforge.net/corefonts/arial32.exe",
    "85297a4d146e9c87ac6f74822734bdee5f4b2a722d7eaa584b7f2cbf76f478f6",
    554_208,
);
const ARIAL_BLACK: [Step; 2] = font_cabinet(
    "arialb32.exe",
    "https://downloads.sourceforge.net/corefonts/arialb32.exe",
    "a425f0ffb6a1a5ede5b979ed6177f4f4f4fdef6ae7c302a7b7720ef332fec0a8",
    168_176,
);
const COMIC: [Step; 2] = font_cabinet(
    "comic32.exe",
    "https://downloads.sourceforge.net/corefonts/comic32.exe",
    "9c6df3feefde26d4e41d4a4fe5db2a89f9123a772594d7f59afd062625cd204e",
    246_008,
);
const COURIER: [Step; 2] = font_cabinet(
    "courie32.exe",
    "https://downloads.sourceforge.net/corefonts/courie32.exe",
    "bb511d861655dde879ae552eb86b134d6fae67cb58502e6ff73ec5d9151f3384",
    646_368,
);
const GEORGIA: [Step; 2] = font_cabinet(
    "georgi32.exe",
    "https://downloads.sourceforge.net/corefonts/georgi32.exe",
    "2c2c7dcda6606ea5cf08918fb7cd3f3359e9e84338dc690013f20cd42e930301",
    392_440,
);
const IMPACT: [Step; 2] = font_cabinet(
    "impact32.exe",
    "https://downloads.sourceforge.net/corefonts/impact32.exe",
    "6061ef3b7401d9642f5dfdb5f2b376aa14663f6275e60a51207ad4facf2fccfb",
    173_288,
);
const TIMES: [Step; 2] = font_cabinet(
    "times32.exe",
    "https://downloads.sourceforge.net/corefonts/times32.exe",
    "db56595ec6ef5d3de5c24994f001f03b2a13e37cee27bc25c58f6f43e8f807ab",
    661_728,
);
const TREBUCHET: [Step; 2] = font_cabinet(
    "trebuc32.exe",
    "https://downloads.sourceforge.net/corefonts/trebuc32.exe",
    "5a690d9bb8510be1b8b4fe49f1f2319651fe51bbe54775ddddd8ef0bd07fdac9",
    357_200,
);
const VERDANA: [Step; 2] = font_cabinet(
    "verdan32.exe",
    "https://downloads.sourceforge.net/corefonts/verdan32.exe",
    "c1cb61255e363166794e47664e2f21af8e3a26cb6346eb8d2ae2fa85dd5aad96",
    351_992,
);
const WEBDINGS: [Step; 2] = font_cabinet(
    "webdin32.exe",
    "https://downloads.sourceforge.net/corefonts/webdin32.exe",
    "64595b5abc1080fba8610c5c34fab5863408e806aafe84653ca8575bed17d75a",
    185_072,
);

const DIRECTX_JUNE_2010: Download = Download {
    url: "https://download.microsoft.com/download/8/4/A/84A35BF1-DAFE-4AE8-82AF-AD2AE20B6B14/directx_Jun2010_redist.exe",
    sha256: "053f76dcbb28802e23341b6a787e3b0791c0fa5c8d4d011b1044172dbf89c73b",
    size: 100_275_120,
    file_name: "directx_Jun2010_redist.exe",
};

const XACT_MEMBERS: &[Member] = &[
    Member::matching("xactengine*.dll"),
    Member::matching("xaudio*.dll"),
    Member::matching("x3daudio*.dll"),
    Member::matching("xapofx*.dll"),
];

const XACT_OVERRIDES: &[&str] = &[
    "xaudio2_0",
    "xaudio2_1",
    "xaudio2_2",
    "xaudio2_3",
    "xaudio2_4",
    "xaudio2_5",
    "xaudio2_6",
    "xaudio2_7",
    "x3daudio1_0",
    "x3daudio1_1",
    "x3daudio1_2",
    "x3daudio1_3",
    "x3daudio1_4",
    "x3daudio1_5",
    "x3daudio1_6",
    "x3daudio1_7",
    "xapofx1_1",
    "xapofx1_2",
    "xapofx1_3",
    "xapofx1_4",
    "xapofx1_5",
    "xactengine2_0",
    "xactengine2_1",
    "xactengine2_2",
    "xactengine2_3",
    "xactengine2_4",
    "xactengine2_5",
    "xactengine2_6",
    "xactengine2_7",
    "xactengine2_8",
    "xactengine2_9",
    "xactengine2_10",
    "xactengine3_0",
    "xactengine3_1",
    "xactengine3_2",
    "xactengine3_3",
    "xactengine3_4",
    "xactengine3_5",
    "xactengine3_6",
    "xactengine3_7",
];

const XACT_SERVERS: &[&str] = &[
    "xactengine2_0.dll",
    "xactengine2_1.dll",
    "xactengine2_2.dll",
    "xactengine2_3.dll",
    "xactengine2_4.dll",
    "xactengine2_5.dll",
    "xactengine2_6.dll",
    "xactengine2_7.dll",
    "xactengine2_8.dll",
    "xactengine2_9.dll",
    "xactengine2_10.dll",
    "xactengine3_0.dll",
    "xactengine3_1.dll",
    "xactengine3_2.dll",
    "xactengine3_3.dll",
    "xactengine3_4.dll",
    "xactengine3_5.dll",
    "xactengine3_6.dll",
    "xactengine3_7.dll",
    "xaudio2_0.dll",
    "xaudio2_1.dll",
    "xaudio2_2.dll",
    "xaudio2_3.dll",
    "xaudio2_4.dll",
    "xaudio2_5.dll",
    "xaudio2_6.dll",
    "xaudio2_7.dll",
];

const VC14_OVERRIDES: &[&str] = &[
    "concrt140",
    "msvcp140",
    "msvcp140_1",
    "msvcp140_2",
    "msvcp140_atomic_wait",
    "msvcp140_codecvt_ids",
    "vcamp140",
    "vccorlib140",
    "vcomp140",
    "vcruntime140",
    "vcruntime140_1",
];

const NET_FRAMEWORK_4: &[RegistryValue] = &[
    RegistryValue {
        key: "HKLM\\Software\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full",
        name: "Install",
        data: Data::Dword(1),
    },
    RegistryValue {
        key: "HKLM\\Software\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full",
        name: "Version",
        data: Data::String("4.0.30319"),
    },
    RegistryValue {
        key: "HKLM\\Software\\Microsoft\\.NETFramework",
        name: "OnlyUseLatestCLR",
        data: Data::Dword(1),
    },
    RegistryValue {
        key: "HKLM\\Software\\Wow6432Node\\.NETFramework",
        name: "OnlyUseLatestCLR",
        data: Data::Dword(1),
    },
];

const SANS: &str = "Source Han Sans";
const SANS_SC: &str = "Source Han Sans SC";
const SANS_TC: &str = "Source Han Sans TC";
const SANS_K: &str = "Source Han Sans K";
const SERIF: &str = "Source Han Serif";
const SERIF_SC: &str = "Source Han Serif SC";
const SERIF_TC: &str = "Source Han Serif TC";
const SERIF_K: &str = "Source Han Serif K";

const CJK_REPLACEMENTS: &[FontReplacement] = &[
    replace("MS Gothic", SANS),
    replace("MS PGothic", SANS),
    replace("MS UI Gothic", SANS),
    replace("Meiryo", SANS),
    replace("Meiryo UI", SANS),
    replace("Yu Gothic", SANS),
    replace("Yu Gothic UI", SANS),
    replace("ＭＳ ゴシック", SANS),
    replace("ＭＳ Ｐゴシック", SANS),
    replace("メイリオ", SANS),
    replace("游ゴシック", SANS),
    replace("MS Mincho", SERIF),
    replace("MS PMincho", SERIF),
    replace("Yu Mincho", SERIF),
    replace("ＭＳ 明朝", SERIF),
    replace("ＭＳ Ｐ明朝", SERIF),
    replace("游明朝", SERIF),
    replace("Microsoft YaHei", SANS_SC),
    replace("Microsoft YaHei UI", SANS_SC),
    replace("SimHei", SANS_SC),
    replace("DengXian", SANS_SC),
    replace("微软雅黑", SANS_SC),
    replace("黑体", SANS_SC),
    replace("SimSun", SERIF_SC),
    replace("NSimSun", SERIF_SC),
    replace("SimSun-ExtB", SERIF_SC),
    replace("FangSong", SERIF_SC),
    replace("KaiTi", SERIF_SC),
    replace("宋体", SERIF_SC),
    replace("新宋体", SERIF_SC),
    replace("Microsoft JhengHei", SANS_TC),
    replace("Microsoft JhengHei UI", SANS_TC),
    replace("微軟正黑體", SANS_TC),
    replace("MingLiU", SERIF_TC),
    replace("PMingLiU", SERIF_TC),
    replace("MingLiU-ExtB", SERIF_TC),
    replace("PMingLiU-ExtB", SERIF_TC),
    replace("DFKai-SB", SERIF_TC),
    replace("細明體", SERIF_TC),
    replace("新細明體", SERIF_TC),
    replace("Malgun Gothic", SANS_K),
    replace("Gulim", SANS_K),
    replace("GulimChe", SANS_K),
    replace("Dotum", SANS_K),
    replace("DotumChe", SANS_K),
    replace("맑은 고딕", SANS_K),
    replace("굴림", SANS_K),
    replace("돋움", SANS_K),
    replace("Batang", SERIF_K),
    replace("BatangChe", SERIF_K),
    replace("Gungsuh", SERIF_K),
    replace("바탕", SERIF_K),
    replace("궁서", SERIF_K),
];

pub(crate) const DEPENDENCIES: &[Dependency] = &[
    Dependency {
        id: "vcrun2005",
        name: "dependency-vcrun2005",
        category: Category::Runtimes,
        version: "8.0.50727.6195",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x86.EXE",
                sha256: "8648c5fc29c44b9112fe52f9a33f80e7fc42d10f3b5b42b2121542a13e44adfd",
                size: 2_710_520,
                file_name: "vcredist_x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x64.EXE",
                sha256: "4487570bd86e2e1aac29db2a1d0a91eb63361fcaac570808eb327cd4e0e2240d",
                size: 3_179_000,
                file_name: "vcredist_x64.exe",
            }),
            run("vcredist_x86.exe", MSI_QUIET, MSI_SUCCESS),
            run("vcredist_x64.exe", MSI_QUIET, MSI_SUCCESS),
            native_builtin(&["atl80", "msvcm80", "msvcp80", "msvcr80", "vcomp"]),
        ],
    },
    Dependency {
        id: "vcrun2008",
        name: "dependency-vcrun2008",
        category: Category::Runtimes,
        version: "9.0.30729.6161",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x86.exe",
                sha256: "8742bcbf24ef328a72d2a27b693cc7071e38d3bb4b9b44dec42aa3d2c8d61d92",
                size: 4_483_040,
                file_name: "vcredist_x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe",
                sha256: "c5e273a4a16ab4d5471e91c7477719a2f45ddadb76c7f98a38fa5074a6838654",
                size: 5_211_080,
                file_name: "vcredist_x64.exe",
            }),
            run("vcredist_x86.exe", MSI_QUIET, MSI_SUCCESS),
            run("vcredist_x64.exe", MSI_QUIET, MSI_SUCCESS),
            native_builtin(&["atl90", "msvcm90", "msvcp90", "msvcr90", "vcomp90"]),
        ],
    },
    Dependency {
        id: "vcrun2010",
        name: "dependency-vcrun2010",
        category: Category::Runtimes,
        version: "10.0.40219.325",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/5/B/C/5BC5DBB3-652D-4DCE-B14A-475AB85EEF6E/vcredist_x86.exe",
                sha256: "31d32fa39d52cac9a765a43660431f7a127eee784b54b2f5e2af3e2b763a1af8",
                size: 5_076_456,
                file_name: "vcredist_x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.microsoft.com/download/A/8/0/A80747C3-41BD-45DF-B505-E9710D2744E0/vcredist_x64.exe",
                sha256: "2fddbc3aaaab784c16bc673c3bae5f80929d5b372810dbc28649283566d33255",
                size: 5_677_032,
                file_name: "vcredist_x64.exe",
            }),
            run("vcredist_x86.exe", &["/q", "/norestart"], MSI_SUCCESS),
            run("vcredist_x64.exe", &["/q", "/norestart"], MSI_SUCCESS),
            native_builtin(&["atl100", "msvcp100", "msvcr100", "vcomp100"]),
        ],
    },
    Dependency {
        id: "vcrun2012",
        name: "dependency-vcrun2012",
        category: Category::Runtimes,
        version: "11.0.61030",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x86.exe",
                sha256: "b924ad8062eaf4e70437c8be50fa612162795ff0839479546ce907ffa8d6e386",
                size: 6_554_576,
                file_name: "vcredist_x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe",
                sha256: "681be3e5ba9fd3da02c09d7e565adfa078640ed66a0d58583efad2c1e3cc4064",
                size: 7_186_992,
                file_name: "vcredist_x64.exe",
            }),
            run("vcredist_x86.exe", BURN_QUIET, BURN_SUCCESS),
            run("vcredist_x64.exe", BURN_QUIET, BURN_SUCCESS),
            native_builtin(&["atl110", "msvcp110", "msvcr110", "vcomp110"]),
        ],
    },
    Dependency {
        id: "vcrun2013",
        name: "dependency-vcrun2013",
        category: Category::Runtimes,
        version: "12.0.40660",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/0/5/6/056dcda9-d667-4e27-8001-8a0c6971d6b1/vcredist_x86.exe",
                sha256: "89f4e593ea5541d1c53f983923124f9fd061a1c0c967339109e375c661573c17",
                size: 6_510_544,
                file_name: "vcredist_x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.microsoft.com/download/0/5/6/056dcda9-d667-4e27-8001-8a0c6971d6b1/vcredist_x64.exe",
                sha256: "20e2645b7cd5873b1fa3462b99a665ac8d6e14aae83ded9d875fea35ffdd7d7e",
                size: 7_201_032,
                file_name: "vcredist_x64.exe",
            }),
            Step::RemoveFiles {
                folder: Folder::SysWow64,
                files: &["msvcp120.dll", "msvcr120.dll", "vcomp120.dll"],
            },
            Step::RemoveFiles {
                folder: Folder::System32,
                files: &["msvcp120.dll", "msvcr120.dll", "vcomp120.dll"],
            },
            run("vcredist_x86.exe", BURN_QUIET, BURN_SUCCESS),
            run("vcredist_x64.exe", BURN_QUIET, BURN_SUCCESS),
            native_builtin(&["atl120", "msvcp120", "msvcr120", "vcomp120"]),
        ],
    },
    Dependency {
        id: "vcrun2022",
        name: "dependency-vcrun2022",
        category: Category::Runtimes,
        version: "14.44.35211",
        requires: &[],
        conflicts: &["vcrun2026"],
        steps: &[
            Step::Download(Download {
                url: "https://download.visualstudio.microsoft.com/download/pr/e9604e21-4b79-4096-a4b3-1b63d4b55b4d/0C09F2611660441084CE0DF425C51C11E147E6447963C3690F97E0B25C55ED64/VC_redist.x86.exe",
                sha256: "0c09f2611660441084ce0df425c51c11e147e6447963c3690f97e0b25c55ed64",
                size: 13_953_392,
                file_name: "VC_redist.x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.visualstudio.microsoft.com/download/pr/e9604e21-4b79-4096-a4b3-1b63d4b55b4d/CC0FF0EB1DC3F5188AE6300FAEF32BF5BEEBA4BDD6E8E445A9184072096B713B/VC_redist.x64.exe",
                sha256: "cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b",
                size: 25_635_768,
                file_name: "VC_redist.x64.exe",
            }),
            Step::Extract(Extract {
                from: Source::Nested {
                    file: "VC_redist.x86.exe",
                    archives: &["a10"],
                },
                members: &[
                    Member::renamed("msvcp140.dll_x86", "msvcp140.dll"),
                    Member::renamed("msvcp140_2.dll_x86", "msvcp140_2.dll"),
                ],
                into: Folder::SysWow64,
            }),
            Step::Extract(Extract {
                from: Source::Nested {
                    file: "VC_redist.x64.exe",
                    archives: &["a12"],
                },
                members: &[
                    Member::renamed("msvcp140.dll_amd64", "msvcp140.dll"),
                    Member::renamed("msvcp140_2.dll_amd64", "msvcp140_2.dll"),
                ],
                into: Folder::System32,
            }),
            run("VC_redist.x86.exe", BURN_QUIET, BURN_SUCCESS),
            run("VC_redist.x64.exe", BURN_QUIET, BURN_SUCCESS),
            native_builtin(VC14_OVERRIDES),
        ],
    },
    Dependency {
        id: "vcrun2026",
        name: "dependency-vcrun2026",
        category: Category::Runtimes,
        version: "14.52.37029",
        requires: &[],
        conflicts: &["vcrun2022"],
        steps: &[
            Step::Download(Download {
                url: "https://download.visualstudio.microsoft.com/download/pr/78d061c5-9ef3-42ab-98ed-3309d1095dc4/7B0117E6E20E9E349029C000A8A2715A52CF37C15B6BB697B2908E8BC7066CDF/VC_redist.x86.exe",
                sha256: "7b0117e6e20e9e349029c000a8a2715a52cf37c15b6bb697b2908e8bc7066cdf",
                size: 6_919_464,
                file_name: "VC_redist.x86.exe",
            }),
            Step::Download(Download {
                url: "https://download.visualstudio.microsoft.com/download/pr/78d061c5-9ef3-42ab-98ed-3309d1095dc4/9C02C9ED120F671B900E6B9471D890E3B2414117A7E53F4AE2E855466FA2B7C9/VC_redist.x64.exe",
                sha256: "9c02c9ed120f671b900e6b9471d890e3b2414117a7e53f4ae2e855466fa2b7c9",
                size: 18_863_624,
                file_name: "VC_redist.x64.exe",
            }),
            Step::Extract(Extract {
                from: Source::Nested {
                    file: "VC_redist.x86.exe",
                    archives: &["a2"],
                },
                members: &[
                    Member::renamed("msvcp140.dll_x86", "msvcp140.dll"),
                    Member::renamed("msvcp140_2.dll_x86", "msvcp140_2.dll"),
                ],
                into: Folder::SysWow64,
            }),
            Step::Extract(Extract {
                from: Source::Nested {
                    file: "VC_redist.x64.exe",
                    archives: &["a4"],
                },
                members: &[
                    Member::renamed("msvcp140.dll_amd64", "msvcp140.dll"),
                    Member::renamed("msvcp140_2.dll_amd64", "msvcp140_2.dll"),
                ],
                into: Folder::System32,
            }),
            run("VC_redist.x86.exe", BURN_QUIET, BURN_SUCCESS),
            run("VC_redist.x64.exe", BURN_QUIET, BURN_SUCCESS),
            native_builtin(VC14_OVERRIDES),
        ],
    },
    Dependency {
        id: "dotnet40",
        name: "dependency-dotnet40",
        category: Category::DotNet,
        version: "4.0.30319.1",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/9/5/A/95A9616B-7A37-4AF6-BC36-D6EA96C8DAAE/dotNetFx40_Full_x86_x64.exe",
                sha256: "65e064258f2e418816b304f646ff9e87af101e4c9552ab064bb74d281c38659f",
                size: 50_449_456,
                file_name: "dotNetFx40_Full_x86_x64.exe",
            }),
            Step::RemoveWineMono,
            Step::AsWindows {
                version: LegacyWindows::WindowsXp,
                steps: &[Step::RunInstaller(RunInstaller {
                    program: Executable::Downloaded("dotNetFx40_Full_x86_x64.exe"),
                    arguments: &["/q", "/c:install.exe /q"],
                    success: MSI_SUCCESS,
                    dll_overrides: BUILTIN_FUSION,
                })],
            },
            Step::DllOverrides {
                dlls: &["mscoree"],
                mode: DllMode::Native,
            },
            Step::Registry(NET_FRAMEWORK_4),
        ],
    },
    Dependency {
        id: "dotnet48",
        name: "dependency-dotnet48",
        category: Category::DotNet,
        version: "4.8.3761.0",
        requires: &["dotnet40"],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.visualstudio.microsoft.com/download/pr/7afca223-55d2-470a-8edc-6a1739ae3252/abd170b4b0ec15ad0222a809b761a036/ndp48-x86-x64-allos-enu.exe",
                sha256: "95889d6de3f2070c07790ad6cf2000d33d9a1bdfc6a381725ab82ab1c314fd53",
                size: 72_721_568,
                file_name: "ndp48-x86-x64-allos-enu.exe",
            }),
            Step::RemoveWineMono,
            Step::AsWindows {
                version: LegacyWindows::Windows7,
                steps: &[Step::RunInstaller(RunInstaller {
                    program: Executable::Downloaded("ndp48-x86-x64-allos-enu.exe"),
                    arguments: &["/sfxlang:1027", "/q", "/norestart"],
                    success: MSI_SUCCESS,
                    dll_overrides: BUILTIN_FUSION,
                })],
            },
            Step::DllOverrides {
                dlls: &["mscoree"],
                mode: DllMode::Native,
            },
        ],
    },
    Dependency {
        id: "dotnetdesktop6",
        name: "dependency-dotnetdesktop6",
        category: Category::DotNet,
        version: "6.0.36",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/6.0.36/windowsdesktop-runtime-6.0.36-win-x64.exe",
                sha256: "0d20debb26fc8b2bc84f25fbd9d4596a6364af8517ebf012e8b871127b798941",
                size: 57_380_656,
                file_name: "windowsdesktop-runtime-6.0.36-win-x64.exe",
            }),
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/6.0.36/windowsdesktop-runtime-6.0.36-win-x86.exe",
                sha256: "4e77bd970df0a06528ee88d33e4a8c9fb85beedbdd7219b017083acf0c3aa39e",
                size: 52_173_224,
                file_name: "windowsdesktop-runtime-6.0.36-win-x86.exe",
            }),
            run(
                "windowsdesktop-runtime-6.0.36-win-x64.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
            run(
                "windowsdesktop-runtime-6.0.36-win-x86.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
        ],
    },
    Dependency {
        id: "dotnetdesktop8",
        name: "dependency-dotnetdesktop8",
        category: Category::DotNet,
        version: "8.0.34",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/8.0.34/windowsdesktop-runtime-8.0.34-win-x64.exe",
                sha256: "37aa8a02acc1973ddd7e3de993a02007ccef26b48fa35b09d087fa8ab4602795",
                size: 58_431_296,
                file_name: "windowsdesktop-runtime-8.0.34-win-x64.exe",
            }),
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/8.0.34/windowsdesktop-runtime-8.0.34-win-x86.exe",
                sha256: "5c3b9172c69593b28b42df5e9def6d4e1e35085f7bc9b38fb3ac085ed790bcae",
                size: 53_693_344,
                file_name: "windowsdesktop-runtime-8.0.34-win-x86.exe",
            }),
            run(
                "windowsdesktop-runtime-8.0.34-win-x64.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
            run(
                "windowsdesktop-runtime-8.0.34-win-x86.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
        ],
    },
    Dependency {
        id: "dotnetdesktop9",
        name: "dependency-dotnetdesktop9",
        category: Category::DotNet,
        version: "9.0.23",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/9.0.23/windowsdesktop-runtime-9.0.23-win-x64.exe",
                sha256: "eefb60bd0f3fb33c0787074cebc0467ffba32bcb01088613121649fc3bdb4a27",
                size: 60_732_976,
                file_name: "windowsdesktop-runtime-9.0.23-win-x64.exe",
            }),
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/9.0.23/windowsdesktop-runtime-9.0.23-win-x86.exe",
                sha256: "8ec9c835bd1da748e18e100201f5a9551521b94c0165f19546749b72cbccd487",
                size: 55_523_896,
                file_name: "windowsdesktop-runtime-9.0.23-win-x86.exe",
            }),
            run(
                "windowsdesktop-runtime-9.0.23-win-x64.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
            run(
                "windowsdesktop-runtime-9.0.23-win-x86.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
        ],
    },
    Dependency {
        id: "dotnetdesktop10",
        name: "dependency-dotnetdesktop10",
        category: Category::DotNet,
        version: "10.0.15",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/10.0.15/windowsdesktop-runtime-10.0.15-win-x64.exe",
                sha256: "e61b030c1673edfa3c0844502eff83198c46af9e7df70dfc6e2efc5b11ea513a",
                size: 60_066_584,
                file_name: "windowsdesktop-runtime-10.0.15-win-x64.exe",
            }),
            Step::Download(Download {
                url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/10.0.15/windowsdesktop-runtime-10.0.15-win-x86.exe",
                sha256: "0f55fc79174ea8daa11c339fba629b286ba6cadbb920a77de366b408b15315a5",
                size: 55_617_744,
                file_name: "windowsdesktop-runtime-10.0.15-win-x86.exe",
            }),
            run(
                "windowsdesktop-runtime-10.0.15-win-x64.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
            run(
                "windowsdesktop-runtime-10.0.15-win-x86.exe",
                BURN_QUIET,
                BURN_SUCCESS,
            ),
        ],
    },
    Dependency {
        id: "corefonts",
        name: "dependency-corefonts",
        category: Category::Fonts,
        version: "2.0",
        requires: &[],
        conflicts: &[],
        steps: &[
            ANDALE[0],
            ANDALE[1],
            ARIAL[0],
            ARIAL[1],
            ARIAL_BLACK[0],
            ARIAL_BLACK[1],
            COMIC[0],
            COMIC[1],
            COURIER[0],
            COURIER[1],
            GEORGIA[0],
            GEORGIA[1],
            IMPACT[0],
            IMPACT[1],
            TIMES[0],
            TIMES[1],
            TREBUCHET[0],
            TREBUCHET[1],
            VERDANA[0],
            VERDANA[1],
            WEBDINGS[0],
            WEBDINGS[1],
            Step::RegisterFonts,
        ],
    },
    Dependency {
        id: "cjkfonts",
        name: "dependency-cjkfonts",
        category: Category::Fonts,
        version: "sans-2.005-serif-2.003",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://github.com/adobe-fonts/source-han-sans/releases/download/2.005R/01_SourceHanSans.ttc.zip",
                sha256: "a024cf1759494847cd47aae4379bcb3dc530017c709f3f503ee0ed918dd92952",
                size: 95_833_687,
                file_name: "01_SourceHanSans.ttc.zip",
            }),
            Step::Download(Download {
                url: "https://github.com/adobe-fonts/source-han-serif/releases/download/2.003R/01_SourceHanSerif.ttc.zip",
                sha256: "6ee689ab57894ae35af604a73e95c372bda0306610ffa179a4708e8cd47a795f",
                size: 138_703_713,
                file_name: "01_SourceHanSerif.ttc.zip",
            }),
            Step::Extract(Extract {
                from: Source::File("01_SourceHanSans.ttc.zip"),
                members: &[Member::matching("SourceHanSans.ttc")],
                into: Folder::Fonts,
            }),
            Step::Extract(Extract {
                from: Source::File("01_SourceHanSerif.ttc.zip"),
                members: &[Member::matching("SourceHanSerif.ttc")],
                into: Folder::Fonts,
            }),
            Step::RegisterFonts,
            Step::FontReplacements(CJK_REPLACEMENTS),
        ],
    },
    Dependency {
        id: "xact",
        name: "dependency-xact",
        category: Category::Media,
        version: "9.29.1974",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(DIRECTX_JUNE_2010),
            Step::Extract(Extract {
                from: Source::Nested {
                    file: "directx_Jun2010_redist.exe",
                    archives: &["*_xact_*x86*", "*_x3daudio_*x86*", "*_xaudio_*x86*"],
                },
                members: XACT_MEMBERS,
                into: Folder::SysWow64,
            }),
            native_builtin(XACT_OVERRIDES),
            Step::Register(Register {
                architecture: Architecture::X86,
                dlls: XACT_SERVERS,
            }),
        ],
    },
    Dependency {
        id: "xact_x64",
        name: "dependency-xact_x64",
        category: Category::Media,
        version: "9.29.1974",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(DIRECTX_JUNE_2010),
            Step::Extract(Extract {
                from: Source::Nested {
                    file: "directx_Jun2010_redist.exe",
                    archives: &["*_xact_*x64*", "*_x3daudio_*x64*", "*_xaudio_*x64*"],
                },
                members: XACT_MEMBERS,
                into: Folder::System32,
            }),
            native_builtin(XACT_OVERRIDES),
            Step::Register(Register {
                architecture: Architecture::X64,
                dlls: XACT_SERVERS,
            }),
        ],
    },
    Dependency {
        id: "d3dcompiler_47",
        name: "dependency-d3dcompiler_47",
        category: Category::Media,
        version: "6.3.9600.16384",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://download.microsoft.com/download/B/0/C/B0C80BA3-8AD6-4958-810B-6882485230B5/standalonesdk/Installers/2630bae9681db6a9f6722366f47d055c.cab",
                sha256: "d0440eb81c532dc23639c0c63f2fcde9deddb23bb4cce01c19ac6b96cc3e269d",
                size: 1_488_323,
                file_name: "2630bae9681db6a9f6722366f47d055c.cab",
            }),
            Step::Download(Download {
                url: "https://download.microsoft.com/download/B/0/C/B0C80BA3-8AD6-4958-810B-6882485230B5/standalonesdk/Installers/61d57a7a82309cd161a854a6f4619e52.cab",
                sha256: "f736e161547095bb8d98c636b85fdfeb4070fefeee3c3745db3ce88f6eb1d9de",
                size: 1_776_364,
                file_name: "61d57a7a82309cd161a854a6f4619e52.cab",
            }),
            Step::Extract(Extract {
                from: Source::File("2630bae9681db6a9f6722366f47d055c.cab"),
                members: &[Member::renamed(
                    "fila319f706acfa16d6707473ebf29bdc7f",
                    "d3dcompiler_47.dll",
                )],
                into: Folder::SysWow64,
            }),
            Step::Extract(Extract {
                from: Source::File("61d57a7a82309cd161a854a6f4619e52.cab"),
                members: &[Member::renamed(
                    "fil3585cb2ea5db13cc0838f8d06b5c9679",
                    "d3dcompiler_47.dll",
                )],
                into: Folder::System32,
            }),
            Step::DllOverrides {
                dlls: &["d3dcompiler_47"],
                mode: DllMode::Native,
            },
        ],
    },
    Dependency {
        id: "openal",
        name: "dependency-openal",
        category: Category::Media,
        version: "2.0.7.0",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://www.openal.org/downloads/oalinst.zip",
                sha256: "d165bcb7628fd950d14847585468cc11943b2a1da92a59a839d397c68f9d4b06",
                size: 590_434,
                file_name: "oalinst.zip",
            }),
            Step::Extract(Extract {
                from: Source::File("oalinst.zip"),
                members: &[Member::matching("oalinst.exe")],
                into: Folder::Work,
            }),
            Step::RunInstaller(RunInstaller {
                program: Executable::Extracted("oalinst.exe"),
                arguments: &["/silent"],
                success: EXIT_SUCCESS,
                dll_overrides: &[],
            }),
        ],
    },
    Dependency {
        id: "physx",
        name: "dependency-physx",
        category: Category::Other,
        version: "9.23.1019",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://us.download.nvidia.com/Windows/9.23.1019/PhysX_9.23.1019_SystemSoftware.exe",
                sha256: "9b42b84e881769d681e09f62a1b51532616b2e6a2d5d99d0ccae6eb5fbbc208c",
                size: 29_417_888,
                file_name: "PhysX_9.23.1019_SystemSoftware.exe",
            }),
            run("PhysX_9.23.1019_SystemSoftware.exe", &["/s"], MSI_SUCCESS),
        ],
    },
    Dependency {
        id: "webview2",
        name: "dependency-webview2",
        category: Category::Web,
        version: "158.0.4370.61",
        requires: &[],
        conflicts: &[],
        steps: &[
            Step::Download(Download {
                url: "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/c9f98371-ad68-4ab8-b2d1-35c992a924bd/MicrosoftEdgeWebView2RuntimeInstallerX64.exe",
                sha256: "e5b687c6ac28691e4d367f2f697e702f387cac7d41c3eacb28a81af1661ad81b",
                size: 294_666_976,
                file_name: "MicrosoftEdgeWebView2RuntimeInstallerX64.exe",
            }),
            run(
                "MicrosoftEdgeWebView2RuntimeInstallerX64.exe",
                &["/silent", "/install"],
                EXIT_SUCCESS,
            ),
            Step::Registry(&[
                RegistryValue {
                    key: "HKLM\\System\\CurrentControlSet\\Services\\edgeupdate",
                    name: "Start",
                    data: Data::Dword(3),
                },
                RegistryValue {
                    key: "HKCU\\Software\\Wine\\AppDefaults\\msedgewebview2.exe",
                    name: "Version",
                    data: Data::String("win7"),
                },
            ]),
        ],
    },
];
