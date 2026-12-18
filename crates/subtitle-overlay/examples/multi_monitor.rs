use subtitle_overlay::*;
fn main() -> Result<()> {
    let overlay = Overlay::builder().target(OutputTarget::All).build()?;
    overlay.upsert(Caption::new("title", "All displays").placement(Placement::TopCenter))?;
    for output in overlay.outputs() {
        std::thread::sleep(std::time::Duration::from_secs(2));
        overlay.set_target(OutputTarget::Id(output.id))?;
        overlay.upsert(Caption::new("title", output.name))?;
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    overlay.close()
}
