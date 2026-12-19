//! Passive captions on composited X11, Wayland Layer Shell and GNOME Shell.
//!
//! The renderer owns its display connection. No GUI toolkit, keyboard listener
//! or audio runtime is required. Clones of [`Overlay`] share one session.
//!
//! ```no_run
//! use std::time::Duration;
//! use subtitle_overlay::{Caption, Overlay, Result};
//!
//! fn main() -> Result<()> {
//!     let overlay = Overlay::new()?;
//!     let ttl = Duration::from_secs(3);
//!     overlay.upsert(Caption::new("speech", "¡Hola!").ttl(ttl))?;
//!     std::thread::sleep(ttl);
//!     overlay.close()
//! }
//! ```
//!
//! Updates may coalesce. A successful call accepts the command and a later
//! [`Event::Submitted`] reports submission, which may precede scanout.
//! Subscribe before the first update to monitor failures.
use overlay_core::{native, Backend, Frame};
pub use overlay_core::{
    Alignment, Caption, CaptionId, CaptionStyle, Error, OutputInfo, OutputTarget, Overflow,
    Placement, Result, Span,
};
use overlay_text::Renderer;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::{
    os::unix::net::UnixDatagram,
    sync::{
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[cfg(feature = "gnome")]
mod gnome;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default)]
/// Auto uses the session type. An explicit backend disables fallback.
pub enum BackendPreference {
    #[default]
    Auto,
    X11,
    Wayland,
    Gnome,
}
#[derive(Clone, Debug)]
/// Best-effort events delivered by [`Overlay::subscribe`].
pub enum Event {
    Ready,
    OutputsChanged,
    /// The previous display is gone. A bounded reconnect is in progress.
    Disconnected {
        generation: u64,
        error: Error,
    },
    /// A new display connection is ready. Refresh any connection-local output IDs.
    Reconnected(u64),
    /// Current revision. Reconfiguration can submit the same revision again.
    Submitted(u64),
    /// The installed fonts lacked glyphs for this caption. No text is included.
    MissingGlyphs {
        output: String,
        id: CaptionId,
        count: usize,
    },
    Failed(Error),
    Closed,
}
#[derive(Clone, Debug)]
/// Snapshot of the selected backend and its current logical outputs.
pub struct Capabilities {
    pub backend: &'static str,
    /// Increments when a fresh connection replaces a lost display.
    pub generation: u64,
    pub connected: bool,
    pub outputs: Vec<OutputInfo>,
}
#[derive(Default)]
/// Session defaults. Use [`OverlayBuilder::build`] to establish a connection.
pub struct OverlayBuilder {
    backend: BackendPreference,
    target: OutputTarget,
    style: CaptionStyle,
}
impl OverlayBuilder {
    pub fn backend(mut self, b: BackendPreference) -> Self {
        self.backend = b;
        self
    }
    pub fn target(mut self, t: OutputTarget) -> Self {
        self.target = t;
        self
    }
    pub fn style(mut self, s: CaptionStyle) -> Self {
        self.style = s;
        self
    }
    /// Validate style, connect to the display and check the initial output target.
    pub fn build(self) -> Result<Overlay> {
        let b = self.backend;
        self.start(move || connect(b))
    }
    fn start(
        self,
        mut open: impl FnMut() -> Result<Box<dyn Backend>> + Send + 'static,
    ) -> Result<Overlay> {
        self.style.validate()?;
        let (wake, read) = UnixDatagram::pair().map_err(native)?;
        wake.set_nonblocking(true).map_err(native)?;
        read.set_nonblocking(true).map_err(native)?;
        let state = Arc::new(Mutex::new(State {
            captions: vec![],
            style: self.style,
            target: self.target,
            hidden: false,
            closed: false,
            version: 0,
            generation: 1,
            target_generation: 1,
            failure: None,
            outputs: vec![],
            listeners: vec![],
        }));
        let shared = state.clone();
        let (send, recv) = mpsc::sync_channel(1);
        let join = thread::Builder::new()
            .name("subtitle-overlay".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let backend = open()?;
                    {
                        let mut state = shared.lock().unwrap();
                        state.outputs = backend.outputs().to_vec();
                        state.check_target(&state.target)?;
                    }
                    let mut renderer = Renderer::default();
                    send.send(backend.name()).map_err(native)?;
                    supervise(backend, &mut open, &mut renderer, &shared, &read)
                }))
                .unwrap_or_else(|_| Err(native("renderer panic")));
                let mut state = shared.lock().unwrap();
                state.closed = true;
                state.outputs.clear();
                if let Err(e) = &result {
                    state.notify(Event::Failed(e.clone()))
                }
                state.notify(Event::Closed);
                result
            })
            .map_err(native)?;
        let Ok(name) = recv.recv() else {
            return join
                .join()
                .map_err(|_| native("renderer panic"))?
                .and(Err(Error::Closed));
        };
        Ok(Overlay {
            inner: Arc::new(Inner {
                state,
                wake,
                name,
                thread: Mutex::new(Some(join)),
            }),
        })
    }
}
fn connect(b: BackendPreference) -> Result<Box<dyn Backend>> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("WAYLAND_SOCKET").is_some()
        || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
    let selected = match b {
        BackendPreference::Auto if wayland => BackendPreference::Wayland,
        BackendPreference::Auto => BackendPreference::X11,
        _ => b,
    };
    match selected {
        #[cfg(feature = "x11")]
        BackendPreference::X11 => Ok(Box::new(overlay_x11::X11::connect()?)),
        #[cfg(feature = "wayland")]
        BackendPreference::Wayland => match overlay_wayland::Wayland::connect() {
            Ok(wl) => Ok(Box::new(wl)),
            #[cfg(feature = "gnome")]
            Err(Error::MissingProtocol(_))
                if matches!(b, BackendPreference::Auto)
                    && std::env::var("XDG_CURRENT_DESKTOP")
                        .unwrap_or_default()
                        .split(':')
                        .any(|de| de.eq_ignore_ascii_case("gnome")) =>
            {
                Ok(Box::new(gnome::Gnome::connect()?))
            }
            Err(error) => Err(error),
        },
        #[cfg(feature = "gnome")]
        BackendPreference::Gnome => Ok(Box::new(gnome::Gnome::connect()?)),
        _ => Err(Error::BackendUnavailable(format!(
            "{selected:?} feature disabled"
        ))),
    }
}
#[derive(Clone)]
struct Entry {
    caption: Arc<Caption>,
    deadline: Option<Instant>,
}
struct State {
    captions: Vec<Entry>,
    style: CaptionStyle,
    target: OutputTarget,
    hidden: bool,
    closed: bool,
    version: u64,
    generation: u64,
    target_generation: u64,
    failure: Option<Error>,
    outputs: Vec<OutputInfo>,
    listeners: Vec<SyncSender<Event>>,
}
impl State {
    fn check_target(&self, t: &OutputTarget) -> Result<()> {
        if self.outputs.iter().any(|o| o.matches(t)) {
            Ok(())
        } else {
            Err(Error::OutputUnavailable)
        }
    }
    fn notify(&mut self, event: Event) {
        self.listeners.retain(|tx| {
            !matches!(
                tx.try_send(event.clone()),
                Err(mpsc::TrySendError::Disconnected(_))
            )
        });
    }
}
struct Inner {
    state: Arc<Mutex<State>>,
    wake: UnixDatagram,
    name: &'static str,
    thread: Mutex<Option<JoinHandle<Result<()>>>>,
}
impl Inner {
    fn signal(&self) -> Result<()> {
        match self.wake.send(&[1]) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(native(e)),
        }
    }
    fn close(&self) -> Result<()> {
        let mut guard = self.thread.lock().unwrap();
        if let Some(thread) = guard.take() {
            self.state.lock().unwrap().closed = true;
            let _ = self.signal();
            thread.join().map_err(|_| native("renderer panic"))??;
        }
        Ok(())
    }
}
impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Cloneable producer. The last handle shuts down the renderer.
#[derive(Clone)]
pub struct Overlay {
    inner: Arc<Inner>,
}
impl Overlay {
    pub fn builder() -> OverlayBuilder {
        OverlayBuilder::default()
    }
    /// Use automatic backend selection and all connected outputs.
    pub fn new() -> Result<Self> {
        Self::builder().build()
    }
    fn change(&self, f: impl FnOnce(&mut State) -> Result<()>) -> Result<()> {
        let mut s = self.inner.state.lock().unwrap();
        if s.closed {
            return Err(Error::Closed);
        }
        f(&mut s)?;
        s.version += 1;
        self.inner.signal()
    }
    /// Output IDs are scoped to this connection. Refresh after output changes.
    pub fn outputs(&self) -> Vec<OutputInfo> {
        self.inner.state.lock().unwrap().outputs.clone()
    }
    pub fn capabilities(&self) -> Capabilities {
        let state = self.inner.state.lock().unwrap();
        Capabilities {
            backend: self.inner.name,
            generation: state.generation,
            connected: !state.closed && state.failure.is_none(),
            outputs: state.outputs.clone(),
        }
    }
    /// Receive up to 64 queued events. Drain promptly as excess events can be dropped.
    pub fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = mpsc::sync_channel(64);
        let mut s = self.inner.state.lock().unwrap();
        if s.closed {
            let _ = tx.send(Event::Closed);
        } else {
            let event = match &s.failure {
                Some(error) => Event::Disconnected {
                    generation: s.generation,
                    error: error.clone(),
                },
                None => Event::Ready,
            };
            let _ = tx.send(event);
            s.listeners.push(tx);
        }
        rx
    }
    /// Replace a caption and restart its TTL. Success acknowledges acceptance.
    pub fn upsert(&self, caption: Caption) -> Result<()> {
        caption.validate()?;
        self.change(move |s| {
            let now = Instant::now();
            s.captions.retain(|e| e.deadline.is_none_or(|t| t > now));
            let deadline = caption.ttl.map(|ttl| now + ttl);
            let pos = s.captions.iter().position(|c| c.caption.id == caption.id);
            let entry = Entry {
                caption: Arc::new(caption),
                deadline,
            };
            if let Some(i) = pos {
                s.captions[i] = entry
            } else if s.captions.len() < 16 {
                s.captions.push(entry)
            } else {
                return Err(Error::ResourceLimit);
            }
            Ok(())
        })
    }
    /// Remove a caption by ID. A missing ID is a successful no-op.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.change(|s| {
            s.captions.retain(|c| c.caption.id != id);
            Ok(())
        })
    }
    /// Delete all current captions, including hidden ones.
    pub fn clear(&self) -> Result<()> {
        self.change(|s| {
            s.captions.clear();
            Ok(())
        })
    }
    /// Withdraw all surfaces while keeping caption state and running TTLs.
    pub fn hide(&self) -> Result<()> {
        self.change(|s| {
            s.hidden = true;
            Ok(())
        })
    }
    /// Resume presentation of unexpired captions.
    pub fn show(&self) -> Result<()> {
        self.change(|s| {
            s.hidden = false;
            Ok(())
        })
    }
    /// Replace defaults for captions without an explicit style override.
    pub fn set_style(&self, style: CaptionStyle) -> Result<()> {
        style.validate()?;
        self.change(|s| {
            s.style = style;
            Ok(())
        })
    }
    /// Retarget all current captions. An unavailable output leaves the old target intact.
    pub fn set_target(&self, target: OutputTarget) -> Result<()> {
        self.change(|s| {
            s.check_target(&target)?;
            s.target = target;
            s.target_generation = s.generation;
            Ok(())
        })
    }
    /// Close the shared session and join its renderer. Safe to call repeatedly.
    pub fn close(&self) -> Result<()> {
        self.inner.close()
    }
}
// A centered layer has no margin anchor on Wayland. Resolve the stack as
// top offsets shared by every backend, with the newest caption at the bottom.
fn center_stack(frames: &mut [Frame], height: u32, extent: u32) {
    let block = extent.saturating_sub(4);
    let mut top = height.saturating_sub(block) / 2;
    for frame in frames
        .iter_mut()
        .rev()
        .filter(|frame| frame.placement == Placement::Center)
    {
        frame.placement = Placement::TopCenter;
        frame.margin = top;
        top += frame.logical_size().1 + 4;
    }
}

// Delay only after a lost display. Producers can still update the bounded state.
// An explicit close interrupts backoff, and updates never extend its deadline.
fn wait_to_retry(shared: &Mutex<State>, read: &UnixDatagram, delay: Duration) -> Result<bool> {
    let until = Instant::now() + delay;
    loop {
        if shared.lock().unwrap().closed {
            return Ok(false);
        }
        let Some(left) = until.checked_duration_since(Instant::now()) else {
            return Ok(true);
        };
        let timeout = Timespec {
            tv_sec: left.as_secs() as _,
            tv_nsec: left.subsec_nanos() as _,
        };
        match poll(&mut [PollFd::new(read, PollFlags::IN)], Some(&timeout)) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(native(e)),
            Ok(_) => {
                let _ = read.recv(&mut [0]);
            }
        }
    }
}

fn supervise(
    mut backend: Box<dyn Backend>,
    open: &mut dyn FnMut() -> Result<Box<dyn Backend>>,
    renderer: &mut Renderer,
    shared: &Mutex<State>,
    read: &UnixDatagram,
) -> Result<()> {
    let original = backend.name();
    let mut attempts = 0;
    loop {
        let started = Instant::now();
        let mut error = match run(&mut *backend, renderer, shared, read) {
            Err(
                e @ (Error::NativeFailure(_)
                | Error::TransparencyUnavailable
                | Error::BackendUnavailable(_)
                | Error::OutputUnavailable),
            ) => e,
            result => return result,
        };
        // All native callbacks and queues belong to this thread and connection.
        // Drop the old connection before accepting any data from a new one.
        drop(backend);
        {
            let mut s = shared.lock().unwrap();
            if s.closed {
                return Ok(());
            }
            s.outputs.clear();
            s.failure = Some(error.clone());
            let generation = s.generation;
            s.notify(Event::Disconnected {
                generation,
                error: error.clone(),
            });
        }
        if started.elapsed() >= Duration::from_secs(30) {
            attempts = 0;
        }
        backend = loop {
            if attempts == 10 {
                return Err(error);
            }
            let delay = Duration::from_millis((100u64 << attempts).min(2000));
            attempts += 1;
            if !wait_to_retry(shared, read, delay)? {
                return Ok(());
            }
            match open() {
                Ok(next) if next.name() == original => break next,
                Ok(_) => {
                    return Err(Error::BackendUnavailable(
                        "backend changed during reconnect".into(),
                    ))
                }
                Err(e) => error = e,
            }
        };
        let mut s = shared.lock().unwrap();
        if s.closed {
            return Ok(());
        }
        s.generation += 1;
        let generation = s.generation;
        s.outputs = backend.outputs().to_vec();
        s.failure = None;
        s.notify(Event::Reconnected(generation));
        s.notify(Event::OutputsChanged);
    }
}

// Entries survive only while selected in consecutive snapshots. Sharing the
// pixel allocation keeps a layer configure from forcing another shaping pass.
struct Cached {
    caption: Arc<Caption>,
    output: OutputInfo,
    style: CaptionStyle,
    stack: u32,
    frame: Frame,
}

fn run(
    backend: &mut dyn Backend,
    renderer: &mut Renderer,
    shared: &Mutex<State>,
    read: &UnixDatagram,
) -> Result<()> {
    let mut cache = std::collections::HashMap::<(String, String), Cached>::new();
    let mut version = 0;
    loop {
        let dirty = backend.dispatch()?;
        let mut s = shared.lock().unwrap();
        if s.closed {
            return Ok(());
        }
        let changed = backend.outputs() != s.outputs;
        if changed {
            s.outputs = backend.outputs().to_vec();
            s.notify(Event::OutputsChanged)
        }
        let now = Instant::now();
        let count = s.captions.len();
        s.captions.retain(|e| e.deadline.is_none_or(|t| t > now));
        if changed || dirty || version != s.version || count != s.captions.len() {
            version = s.version;
            let stale_id =
                matches!(s.target, OutputTarget::Id(_)) && s.target_generation != s.generation;
            let entries = if s.hidden || stale_id {
                vec![]
            } else {
                s.captions.clone()
            };
            let style = s.style.clone();
            let target = s.target.clone();
            drop(s);
            let mut previous = std::mem::take(&mut cache);
            let mut frames = vec![];
            let mut bytes = 0;
            for output in backend.outputs().iter().filter(|o| o.matches(&target)) {
                let first = frames.len();
                let mut offsets = [0; 3];
                for entry in entries.iter().rev() {
                    let offset = &mut offsets[entry.caption.placement as usize];
                    let key = (output.id.clone(), entry.caption.id.clone());
                    let effective = entry.caption.style.as_ref().unwrap_or(&style);
                    let reused = previous.remove(&key).filter(|item| {
                        Arc::ptr_eq(&item.caption, &entry.caption)
                            && &item.output == output
                            && &item.style == effective
                            && item.stack == *offset
                    });
                    let item = if let Some(item) = reused {
                        item
                    } else {
                        let Some(frame) =
                            renderer.render(output, &entry.caption, &style, *offset)?
                        else {
                            continue;
                        };
                        if frame.missing_glyphs != 0 {
                            shared.lock().unwrap().notify(Event::MissingGlyphs {
                                output: output.id.clone(),
                                id: frame.id.clone(),
                                count: frame.missing_glyphs,
                            });
                        }
                        Cached {
                            caption: entry.caption.clone(),
                            output: output.clone(),
                            style: effective.clone(),
                            stack: *offset,
                            frame,
                        }
                    };
                    let frame = item.frame.clone();
                    cache.insert(key, item);
                    bytes += frame.pixels.len();
                    if bytes > 64 * 1024 * 1024 {
                        return Err(Error::ResourceLimit);
                    }
                    *offset += frame.logical_size().1 + 4;
                    frames.push(frame);
                }
                center_stack(
                    &mut frames[first..],
                    output.height,
                    offsets[Placement::Center as usize],
                );
            }
            backend.present(&frames)?;
            shared.lock().unwrap().notify(Event::Submitted(version));
            continue;
        }
        let timeout = s.captions.iter().filter_map(|e| e.deadline).min().map(|t| {
            let d = t.saturating_duration_since(now);
            Timespec {
                tv_sec: d.as_secs() as _,
                tv_nsec: d.subsec_nanos() as _,
            }
        });
        drop(s);
        let mut fds = vec![PollFd::new(read, PollFlags::IN)];
        if let Some(fd) = backend.fd() {
            fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN))
        }
        match poll(&mut fds, timeout.as_ref()) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(native(e)),
            Ok(_) => (),
        }
        if fds[0].revents().contains(PollFlags::IN) {
            while read.recv(&mut [0]).is_ok() {}
        }
    }
}
