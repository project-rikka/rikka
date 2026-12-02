use launcher_instance::Instances;

#[test]
fn servers_round_trip_through_servers_dat() {
    let root = tempfile::tempdir().expect("temporary folder");
    let instances = Instances::new(root.path());
    let instance = instances.create("Servers").expect("instance");
    assert!(instance.servers().expect("no servers yet").is_empty());
    instance
        .add_server("Hypixel", "mc.hypixel.net")
        .expect("server added");
    instance
        .add_server("Local", "localhost:25566")
        .expect("server added");
    let servers = instance.servers().expect("servers list");
    assert_eq!(servers.len(), 2);
    assert_eq!(servers[1].name, "Local");
    assert_eq!(servers[1].address, "localhost:25566");
    instance
        .remove_server("mc.hypixel.net")
        .expect("server removed");
    let servers = instance.servers().expect("servers list");
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].name, "Local");
}
