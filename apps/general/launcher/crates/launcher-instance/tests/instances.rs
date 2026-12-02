use launcher_instance::Instances;

#[test]
fn damaged_config_is_reported_not_fatal() {
    let root = tempfile::tempdir().expect("temporary folder");
    let instances = Instances::new(root.path());
    instances.create("Good").expect("instance");
    std::fs::create_dir(root.path().join("broken")).expect("folder");
    std::fs::write(root.path().join("broken/instance.json"), "{").expect("config");
    let listing = instances.list().expect("instances list");
    assert_eq!(listing.instances.len(), 1);
    assert_eq!(listing.problems.len(), 1);
}
