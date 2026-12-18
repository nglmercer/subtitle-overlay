use subtitle_overlay::*;
fn main() -> Result<()> {
    let overlay = Overlay::new()?;
    for line in std::io::stdin().lines() {
        let text = line.map_err(|e| Error::NativeFailure(e.to_string()))?;
        if text.is_empty() {
            overlay.clear()?
        } else {
            overlay.upsert(Caption::new("line", text))?
        }
    }
    overlay.close()
}
