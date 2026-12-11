use animator_screen::SurfaceRole;

#[test]
fn material_names_suggest_screens_and_lenses() {
    let cases = [
        ("Screen", Some(SurfaceRole::Screen)),
        ("phoneScreen_mat", Some(SurfaceRole::Screen)),
        ("Display.001", Some(SurfaceRole::Screen)),
        ("LCD01", Some(SurfaceRole::Screen)),
        ("tv_panel", Some(SurfaceRole::Screen)),
        ("Monitors", Some(SurfaceRole::Screen)),
        ("画面", Some(SurfaceRole::Screen)),
        ("スマホ_スクリーン", Some(SurfaceRole::Screen)),
        ("ディスプレイ", Some(SurfaceRole::Screen)),
        ("モニター枠なし", Some(SurfaceRole::Screen)),
        ("液晶パネル", Some(SurfaceRole::Screen)),
        ("屏幕", Some(SurfaceRole::Screen)),
        ("显示屏", Some(SurfaceRole::Screen)),
        ("BackLens", Some(SurfaceRole::Lens)),
        ("lenses", Some(SurfaceRole::Lens)),
        ("camera_glass", Some(SurfaceRole::Lens)),
        ("レンズ", Some(SurfaceRole::Lens)),
        ("カメラ穴", Some(SurfaceRole::Lens)),
        ("镜头", Some(SurfaceRole::Lens)),
        ("CameraScreen", Some(SurfaceRole::Screen)),
        ("screenshot", None),
        ("camouflage", None),
        ("Body", None),
        ("", None),
    ];
    for (name, wanted) in cases {
        assert_eq!(SurfaceRole::guess(name), wanted, "{name:?}");
    }
}
