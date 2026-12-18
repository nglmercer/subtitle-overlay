use super::*;
use overlay_core::Frame;
use std::os::fd::BorrowedFd;
use std::time::Duration;

struct Mock {
    outputs: Vec<OutputInfo>,
    presented: mpsc::Sender<Vec<String>>,
}
impl Backend for Mock {
    fn name(&self) -> &'static str {
        "mock"
    }
    fn outputs(&self) -> &[OutputInfo] {
        &self.outputs
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
    fn dispatch(&mut self) -> Result<bool> {
        Ok(false)
    }
    fn present(&mut self, frames: &[Frame]) -> Result<()> {
        self.presented
            .send(frames.iter().map(|f| f.id.clone()).collect())
            .map_err(native)
    }
}

#[test]
fn lifecycle_and_limits() {
    let (tx, rx) = mpsc::channel();
    let next = || rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let overlay = Overlay::builder()
        .start(move || {
            Ok(Box::new(Mock {
                outputs: vec![OutputInfo {
                    id: "a".into(),
                    name: "Virtual".into(),
                    x: 0,
                    y: 0,
                    width: 640,
                    height: 360,
                    scale: 1.,
                    primary: true,
                }],
                presented: tx,
            }))
        })
        .unwrap();
    assert!(matches!(
        overlay.set_target(OutputTarget::Id("invalid".into())),
        Err(Error::OutputUnavailable)
    ));
    let c = Caption::new("a", "Hello");
    overlay.upsert(c.clone()).unwrap();
    assert_eq!(next(), ["a"]);
    overlay.hide().unwrap();
    assert!(next().is_empty());
    overlay.show().unwrap();
    assert_eq!(next(), ["a"]);
    overlay.upsert(c.ttl(Duration::from_millis(150))).unwrap();
    assert_eq!(next(), ["a"]);
    assert!(next().is_empty());
    overlay.hide().unwrap();
    for id in 0..16 {
        overlay.upsert(Caption::new(id.to_string(), "a")).unwrap();
    }
    assert!(matches!(
        overlay.upsert(Caption::new("full", "a")),
        Err(Error::ResourceLimit)
    ));
    overlay.clear().unwrap();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let overlay = overlay.clone();
            thread::spawn(move || {
                for n in 0..1000 {
                    overlay.upsert(Caption::new("live", n.to_string())).unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap()
    }
    overlay.close().unwrap();
    overlay.close().unwrap();
    assert!(matches!(overlay.show(), Err(Error::Closed)));
}
