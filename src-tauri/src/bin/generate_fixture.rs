#[path = "../feasibility.rs"]
mod feasibility;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = feasibility::export_fixture().map_err(std::io::Error::other)?;
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../outputs/feasibility");
    std::fs::create_dir_all(&directory)?;
    let path = directory.join("polyme-fixture.html");
    std::fs::write(&path, bytes)?;
    println!("{}", path.display());
    Ok(())
}
