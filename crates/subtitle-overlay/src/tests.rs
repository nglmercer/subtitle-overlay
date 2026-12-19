use super::*;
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
fn center_stacks_newest_below_previous() {
    let frame = |height, placement| Frame {
        output: "1".into(),
        id: "test".into(),
        width: 100,
        height,
        scale: 2.0,
        pixels: Arc::new(vec![]),
        missing_glyphs: 0,
        margin: 8,
        placement,
    };
    let mut frames = [
        frame(80, Placement::Center),
        frame(60, Placement::BottomCenter),
        frame(120, Placement::Center),
    ];
    center_stack(&mut frames, 600, 108);
    assert_eq!(frames[2].margin, 248);
    assert_eq!(frames[0].margin, 312);
    assert_eq!(frames[1].margin, 8);
    assert_eq!(frames[1].placement, Placement::BottomCenter);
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
                presented: tx.clone(),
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
