use serde_json::{from_str, json};
use std::{
    cell::RefCell,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::mpsc::Receiver,
};
use subtitle_overlay::*;

#[repr(C)]
pub struct SoConfig {
    size: u32,
    version: u32,
    backend: u32,
}
pub struct SubtitleOverlay {
    overlay: Overlay,
    events: Receiver<Event>,
    pending: Option<String>,
}
thread_local! {static LAST_ERROR:RefCell<String>=const{RefCell::new(String::new())};}
fn guard(f: impl FnOnce() -> Result<i32>) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(code)) => code,
        Ok(Err(error)) => {
            LAST_ERROR.with(|e| e.replace(error.to_string()));
            -1
        }
        Err(_) => -2,
    }
}
unsafe fn write(text: &str, out: *mut u8, n: usize) -> i32 {
    if out.is_null() || n <= text.len() {
        return -3;
    }
    std::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len());
    out.add(text.len()).write(0);
    0
}
/// # Safety
/// Pass aligned config and writable output pointers valid through the call.
#[no_mangle]
pub unsafe extern "C" fn so_create(config: *const SoConfig, out: *mut *mut SubtitleOverlay) -> i32 {
    guard(|| {
        if out.is_null() {
            return Err(Error::InvalidCaption);
        }
        out.write(std::ptr::null_mut());
        let c = config.as_ref().ok_or(Error::InvalidCaption)?;
        if c.version != 1 || c.size < std::mem::size_of::<SoConfig>() as u32 {
            return Err(Error::InvalidCaption);
        }
        let backend = match c.backend {
            0 => BackendPreference::Auto,
            1 => BackendPreference::X11,
            2 => BackendPreference::Wayland,
            3 => BackendPreference::Gnome,
            _ => return Err(Error::InvalidCaption),
        };
        let overlay = Overlay::builder().backend(backend).build()?;
        let events = overlay.subscribe();
        out.write(Box::into_raw(Box::new(SubtitleOverlay {
            overlay,
            events,
            pending: None,
        })));
        Ok(0)
    })
}
macro_rules! action {
    ($name:ident,$method:ident) => {
        /// # Safety
        /// Handle must be live and exclusively borrowed by the caller.
        #[no_mangle]
        pub unsafe extern "C" fn $name(handle: *mut SubtitleOverlay) -> i32 {
            guard(|| {
                handle.as_ref().ok_or(Error::Closed)?.overlay.$method()?;
                Ok(0)
            })
        }
    };
}
action!(so_close, close);
action!(so_show, show);
action!(so_hide, hide);
action!(so_clear, clear);
macro_rules! input {
    ($name:ident,$overlay:ident,$text:ident,$call:expr) => {
        /// # Safety
        /// Provide a live handle and a readable byte range for this call.
        #[no_mangle]
        pub unsafe extern "C" fn $name(
            handle: *mut SubtitleOverlay,
            data: *const u8,
            n: usize,
        ) -> i32 {
            guard(|| {
                let $overlay = &handle.as_ref().ok_or(Error::Closed)?.overlay;
                if data.is_null() || n > 131072 {
                    return Err(Error::InvalidCaption);
                }
                let $text = std::str::from_utf8(std::slice::from_raw_parts(data, n))
                    .map_err(|_| Error::InvalidCaption)?;
                $call?;
                Ok(0)
            })
        }
    };
}
input!(so_remove, h, text, h.remove(text));
input!(
    so_upsert,
    h,
    text,
    h.upsert(from_str(text).map_err(|_| Error::InvalidCaption)?)
);
input!(
    so_set_target,
    h,
    text,
    h.set_target(from_str(text).map_err(|_| Error::InvalidCaption)?)
);
input!(
    so_set_style,
    h,
    text,
    h.set_style(from_str(text).map_err(|_| Error::InvalidCaption)?)
);

/// # Safety
/// Output must be writable for n bytes.
#[no_mangle]
pub unsafe extern "C" fn so_last_error(out: *mut u8, n: usize) -> i32 {
    guard(|| Ok(LAST_ERROR.with(|e| write(&e.borrow(), out, n))))
}
/// # Safety
/// Handle must be live and output writable for n bytes.
#[no_mangle]
pub unsafe extern "C" fn so_capabilities(
    handle: *mut SubtitleOverlay,
    out: *mut u8,
    n: usize,
) -> i32 {
    guard(|| {
        let caps = handle.as_ref().ok_or(Error::Closed)?.overlay.capabilities();
        Ok(write(
            &json!({"backend":caps.backend,"generation":caps.generation,"connected":caps.connected,"outputs":caps.outputs}).to_string(),
            out,
            n,
        ))
    })
}
/// # Safety
/// Exclusively borrow a live handle and provide n bytes of writable storage.
#[no_mangle]
pub unsafe extern "C" fn so_poll_event(
    handle: *mut SubtitleOverlay,
    out: *mut u8,
    n: usize,
) -> i32 {
    guard(|| {
        let h = handle.as_mut().ok_or(Error::Closed)?;
        if h.pending.is_none() {
            let Ok(event) = h.events.try_recv() else {
                return Ok(1);
            };
            h.pending = Some(
                match event {
                    Event::Ready => json!({"type":"ready"}),
                    Event::Submitted(version) => json!({"type":"submitted","version":version}),
                    Event::OutputsChanged => json!({"type":"outputs_changed"}),
                    Event::Disconnected { generation,error } => json!({"type":"disconnected","generation":generation,"message":error.to_string()}),
                    Event::Reconnected(generation) => json!({"type":"reconnected","generation":generation}),
                    Event::MissingGlyphs { output, id, count } => json!({"type":"missing_glyphs","output":output,"id":id,"count":count}),
                    Event::Closed => json!({"type":"closed"}),
                    Event::Failed(e) => json!({"type":"error","message":e.to_string()}),
                }
                .to_string(),
            )
        }
        let code = write(h.pending.as_deref().unwrap(), out, n);
        if code == 0 {
            h.pending = None
        }
        Ok(code)
    })
}
/// # Safety
/// Handle must be null or owned and returned by so_create, freed exactly once.
#[no_mangle]
pub unsafe extern "C" fn so_free(handle: *mut SubtitleOverlay) {
    if !handle.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(Box::from_raw(handle))));
    }
}
