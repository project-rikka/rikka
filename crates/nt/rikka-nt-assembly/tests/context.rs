use std::fs;
use std::path::Path;

use rikka_nt_assembly::{Error, Manifest, Program, Store, activation_context, probed_folders};

const PROGRAM: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Vendor.Program" version="1.0.0.0"/>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Example.Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="0123456789abcdef" language="*"/>
  </dependentAssembly></dependency>
  <application><windowsSettings xmlns="urn:settings"><dpiAware>true</dpiAware></windowsSettings></application>
</assembly>"#;

const CONTROLS: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity name="Example.Controls" version="6.0.200.1" processorArchitecture="amd64"
    publicKeyToken="0123456789abcdef" type="win32"/>
  <file name="controls.dll"><windowClass>Button</windowClass>
    <activatableClass name="Example.Controls.Slider" threadingModel="STA"
      xmlns="urn:schemas-microsoft-com:winrt.v1"/></file>
</assembly>"#;

fn install(root: &Path, versions: &[&str]) {
    fs::create_dir_all(root.join("Manifests")).unwrap();
    for version in versions {
        let folder = format!("amd64_example.controls_0123456789abcdef_{version}_none_00");
        fs::create_dir(root.join(&folder)).unwrap();
        fs::write(
            root.join(format!("Manifests/{folder}.manifest")),
            CONTROLS.replace("6.0.200.1", version),
        )
        .unwrap();
    }
}

fn build(root: &Path) -> Result<Vec<u8>, Error> {
    build_of(PROGRAM, root)
}

fn build_of(text: &str, root: &Path) -> Result<Vec<u8>, Error> {
    build_configured(text, "", root)
}

fn build_configured(text: &str, configuration: &str, root: &Path) -> Result<Vec<u8>, Error> {
    let manifest = Manifest::parse(text).unwrap();
    let program = Program {
        manifest: &manifest,
        manifest_path: "C:\\app\\program.exe",
        directory: root,
        shown_directory: "C:\\app\\",
        probed_folders: &probed_folders(configuration),
        architecture: "amd64",
    };
    activation_context(program, &Store::new([root.join("WinSxS")]))
}

struct Reader(Vec<u8>);

impl Reader {
    fn word(&self, at: usize) -> usize {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap()) as usize
    }

    fn text(&self, at: usize, len: usize) -> String {
        let units: Vec<u16> = self.0[at..at + len]
            .as_chunks()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .collect();
        String::from_utf16(&units).unwrap()
    }

    fn section(&self, identifier: usize) -> usize {
        let contents = self.word(0x10);
        let (count, list) = (self.word(contents + 4), self.word(contents + 8));
        (0..count)
            .map(|index| list + index * 16)
            .find(|&entry| self.word(entry) == identifier)
            .map(|entry| self.word(entry + 4))
            .unwrap()
    }

    fn data(&self, section: usize, key: &str) -> usize {
        let (count, list) = (self.word(section + 0x14), self.word(section + 0x18));
        (0..count)
            .map(|index| section + list + index * 0x18)
            .find(|&entry| {
                let (at, len) = (self.word(entry + 4), self.word(entry + 8));
                self.text(section + at, len) == key
            })
            .map(|entry| section + self.word(entry + 12))
            .unwrap()
    }
}

#[test]
fn redirects_libraries_and_classes_to_the_newest_version() {
    let root = tempfile::tempdir().unwrap();
    install(
        &root.path().join("WinSxS"),
        &["6.0.100.1", "6.0.200.1", "5.82.300.1"],
    );
    let context = Reader(build(root.path()).unwrap());
    assert_eq!(&context.0[..4], b"Actx");
    assert_eq!(context.word(0x0c), context.0.len());

    let libraries = context.section(2);
    let library = context.data(libraries, "controls.dll");
    let segment = libraries + context.word(library + 0x10);
    assert_eq!(
        context.text(libraries + context.word(segment + 4), context.word(segment)),
        "C:\\Windows\\WinSxS\\amd64_example.controls_0123456789abcdef_6.0.200.1_none_00\\controls.dll"
    );

    let class = context.data(context.section(3), "Button");
    assert_eq!(
        context.text(class + context.word(class + 0x0c), context.word(class + 8)),
        "6.0.200.1!Button"
    );

    let runtime_classes = context.section(12);
    let runtime_class = context.data(runtime_classes, "Example.Controls.Slider");
    let library_at = runtime_classes + context.word(runtime_class + 0x0c);
    assert_eq!(
        context.text(library_at, context.word(runtime_class + 8)),
        "controls.dll"
    );
    assert_eq!(context.word(runtime_class + 0x10), 1);

    let setting = context.data(context.section(10), "dpiAware");
    assert_eq!(
        context.text(
            setting + context.word(setting + 0x1c),
            context.word(setting + 0x18)
        ),
        "true"
    );
}

#[test]
fn leaves_the_variables_of_a_given_folder_to_the_loader() {
    const FLAGS: usize = 4;
    let root = tempfile::tempdir().unwrap();
    install(&root.path().join("WinSxS"), &["6.0.200.1"]);
    let file = r#"<file name="version.dll" loadFrom="%SystemRoot%\system32\"/><application>"#;
    let text = PROGRAM.replace("<application>", file);
    let context = Reader(build_of(&text, root.path()).unwrap());
    let libraries = context.section(2);
    let library = context.data(libraries, "version.dll");
    assert_eq!(context.word(library + 4), FLAGS);
    let segment = libraries + context.word(library + 0x10);
    assert_eq!(
        context.text(libraries + context.word(segment + 4), context.word(segment)),
        "%SystemRoot%\\system32\\"
    );
}

#[test]
fn tells_the_folder_of_the_program() {
    let root = tempfile::tempdir().unwrap();
    install(&root.path().join("WinSxS"), &["6.0.200.1"]);
    let context = Reader(build(root.path()).unwrap());
    let assemblies = context.section(1);
    let shared = assemblies + context.word(assemblies + 0x24);
    let folder = shared + context.word(shared + 0x30);
    assert_eq!(
        context.text(folder, context.word(shared + 0x2c)),
        "C:\\app\\"
    );
}

#[test]
fn finds_assemblies_programs_installed() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("WinSxS");
    install(&store, &["6.0.100.1"]);
    let family = "amd64_example.controls_0123456789abcdef_none_0123456789abcdef";
    let folder = store.join(format!("Fusion/{family}/6.0/6.0.200.1"));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("controls.manifest"), CONTROLS).unwrap();

    let context = Reader(build(root.path()).unwrap());
    let libraries = context.section(2);
    let library = context.data(libraries, "controls.dll");
    let segment = libraries + context.word(library + 0x10);
    assert_eq!(
        context.text(libraries + context.word(segment + 4), context.word(segment)),
        format!("C:\\Windows\\WinSxS\\Fusion\\{family}\\6.0\\6.0.200.1\\controls.dll")
    );
}

#[test]
fn prefers_an_assembly_next_to_the_program() {
    let root = tempfile::tempdir().unwrap();
    install(&root.path().join("WinSxS"), &["6.0.200.1"]);
    fs::write(root.path().join("Example.Controls.manifest"), CONTROLS).unwrap();
    let context = Reader(build(root.path()).unwrap());
    let libraries = context.section(2);
    let library = context.data(libraries, "controls.dll");
    let segment = libraries + context.word(library + 0x10);
    let path = context.text(libraries + context.word(segment + 4), context.word(segment));
    assert_eq!(path, "C:\\app\\controls.dll");
}

#[test]
fn finds_an_assembly_that_names_its_folder() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Runtime");
    fs::create_dir(&folder).unwrap();
    let named = |text: &str| text.replace("Example.Controls\"", "runtime\\controls\"");
    fs::write(folder.join("controls.manifest"), named(CONTROLS)).unwrap();
    let context = Reader(build_of(&named(PROGRAM), root.path()).unwrap());
    let libraries = context.section(2);
    let library = context.data(libraries, "controls.dll");
    let segment = libraries + context.word(library + 0x10);
    let path = context.text(libraries + context.word(segment + 4), context.word(segment));
    assert_eq!(path, "C:\\app\\runtime\\controls.dll");
}

#[test]
fn finds_an_assembly_in_the_folders_of_the_configuration() {
    let configuration = r#"<configuration><windows>
      <assemblyBinding xmlns="urn:schemas-microsoft-com:asm.v1">
        <probing privatePath="missing; Shared\x64"/>
      </assemblyBinding></windows></configuration>"#;
    let root = tempfile::tempdir().unwrap();
    install(&root.path().join("WinSxS"), &["6.0.200.1"]);
    let folder = root.path().join("shared/x64/Example.Controls");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Example.Controls.manifest"), CONTROLS).unwrap();
    let context = Reader(build_configured(PROGRAM, configuration, root.path()).unwrap());
    let libraries = context.section(2);
    let library = context.data(libraries, "controls.dll");
    let segment = libraries + context.word(library + 0x10);
    let path = context.text(libraries + context.word(segment + 4), context.word(segment));
    assert_eq!(path, "C:\\app\\Shared\\x64\\Example.Controls\\controls.dll");
}

#[test]
fn reports_an_assembly_that_is_missing() {
    let root = tempfile::tempdir().unwrap();
    install(&root.path().join("WinSxS"), &["5.82.300.1"]);
    assert!(matches!(
        build(root.path()),
        Err(Error::NotInstalled(name)) if name.contains("Example.Controls")
    ));
}

#[test]
fn a_name_that_begins_like_another_is_not_taken_for_it() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("WinSxS");
    install(&store, &["6.0.300.1"]);
    let manifests = store.join("Manifests");
    let other = "amd64_example.controls.more_0123456789abcdef_9.0.0.0_none_00.manifest";
    fs::write(manifests.join(other), CONTROLS).unwrap();
    let german = "amd64_example.controls_0123456789abcdef_6.0.900.1_de-de_00.manifest";
    fs::write(manifests.join(german), CONTROLS).unwrap();
    let context = build(root.path()).unwrap();
    let folder: Vec<u8> = "_6.0.300.1_none_"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(context.windows(folder.len()).any(|part| part == folder));
}
