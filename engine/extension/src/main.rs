#[path = "../../src/extension.rs"]
mod extension;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected probe library path")?;
    extension::run(std::path::Path::new(&path), b"probe_init")
}
