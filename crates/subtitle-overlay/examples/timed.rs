use std::time::Duration;
use subtitle_overlay::*;
fn main() -> Result<()> {
    let overlay = Overlay::new()?;
    println!("{:?}", overlay.capabilities());
    let events = overlay.subscribe();
    let text = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "¡Buenos días!\nGood morning!".into());
    overlay.upsert(Caption::new("demo", text).ttl(Duration::from_secs(3)))?;
    std::thread::sleep(Duration::from_secs(4));
    for e in events.try_iter() {
        println!("{e:?}")
    }
    overlay.close()
}
