#[path = "../src/pack.rs"]
mod pack;

use std::path::Path;

fn main() -> anyhow::Result<()> {
    let root = Path::new("project");
    let godot = pack::read(Path::new("godot.pck"))?;
    assert_eq!(godot.len(), 5);
    for name in [
        "project.godot",
        "main.tscn",
        "main.gd",
        "data/café.bin",
        "empty",
    ] {
        assert_eq!(
            godot[&format!("res://{name}")],
            std::fs::read(root.join(name))?
        );
    }
    let output = Path::new("rust.pck");
    pack::export(root, output)?;
    assert_eq!(pack::read(output)?, godot);
    Ok(())
}
