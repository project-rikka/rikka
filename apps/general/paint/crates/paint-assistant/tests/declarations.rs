use paint_assistant::KIT;

#[test]
fn the_kit_declares_every_tool_within_what_clients_show() {
    KIT.offering("Paint").expect("the instructions fit");
    let tools = KIT.declared().expect("prompts should fill");
    let edit = tools
        .iter()
        .find(|tool| tool.name() == "Edit")
        .expect("the edit tool");
    let variants = edit.schema()["properties"]["steps"]["items"]["anyOf"]
        .as_array()
        .expect("one variant per op");
    let mut ops: Vec<&str> = variants
        .iter()
        .filter_map(|variant| variant["properties"]["op"]["enum"][0].as_str())
        .collect();
    ops.sort_unstable();
    ops.dedup();
    assert_eq!(ops.len(), variants.len());
}
