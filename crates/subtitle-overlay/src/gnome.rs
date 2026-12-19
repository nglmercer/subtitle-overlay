use futures_lite::{future::block_on, StreamExt};
use overlay_core::*;
use std::os::{
    fd::{AsFd, BorrowedFd},
    unix::net::UnixDatagram,
};
use zbus::blocking::{Connection, Proxy};
pub struct Gnome {
    connection: Connection,
    changes: UnixDatagram,
    _listener: zbus::Task<()>,
    outputs: Vec<OutputInfo>,
}
impl Gnome {
    pub fn connect() -> Result<Self> {
        let connection = Connection::session().map_err(native)?;
        let (changes, writer) = UnixDatagram::pair().map_err(native)?;
        changes.set_nonblocking(true).map_err(native)?;
        writer.set_nonblocking(true).map_err(native)?;
        let proxy = Self::proxy(&connection)?.into_inner();
        // Shell can disable or reload the extension while captions are idle.
        // Refresh even without another upsert so callers learn of the outage.
        let outputs = block_on(proxy.receive_signal("OutputsChanged")).map_err(native)?;
        let owners = block_on(proxy.receive_owner_changed()).map_err(native)?;
        let mut signals = outputs.map(|_| ()).or(owners.map(|_| ()));
        let listener = connection.inner().executor().spawn(
            async move {
                while signals.next().await.is_some() {
                    let _ = writer.send(&[1]);
                }
                let _ = writer.send(&[1]);
            },
            "overlay-outputs",
        );
        let mut display = Self {
            connection,
            changes,
            _listener: listener,
            outputs: vec![],
        };
        display.refresh()?;
        Ok(display)
    }
    fn refresh(&mut self) -> Result<()> {
        let monitors: Vec<(i32, i32, u32, u32, f64, bool)> = Self::proxy(&self.connection)?
            .call("Outputs", &())
            .map_err(|e| {
                Error::BackendUnavailable(format!(
                    "enable the Subtitle Overlay Shell extension: {e}"
                ))
            })?;
        self.outputs.clear();
        for (i, (x, y, width, height, scale, primary)) in monitors.into_iter().enumerate() {
            self.outputs.push(OutputInfo {
                id: i.to_string(),
                name: format!("Monitor {i}"),
                x,
                y,
                width,
                height,
                scale: scale as f32,
                primary,
            });
        }
        Ok(())
    }
    fn proxy(connection: &Connection) -> Result<Proxy<'static>> {
        Proxy::new(
            connection,
            "org.gnome.Shell.Extensions.SubtitleOverlay",
            "/org/gnome/Shell/Extensions/SubtitleOverlay",
            "org.gnome.Shell.Extensions.SubtitleOverlay",
        )
        .map_err(native)
    }
}
impl Backend for Gnome {
    fn name(&self) -> &'static str {
        "gnome"
    }
    fn outputs(&self) -> &[OutputInfo] {
        &self.outputs
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.changes.as_fd())
    }
    fn dispatch(&mut self) -> Result<bool> {
        if self.changes.recv(&mut [0]).is_ok() {
            self.refresh()?;
            return Ok(true);
        }
        Ok(false)
    }
    fn present(&mut self, frames: &[Frame]) -> Result<()> {
        let mut batch = vec![];
        for f in frames {
            let output = self
                .outputs
                .iter()
                .find(|o| o.id == f.output)
                .ok_or(Error::OutputUnavailable)?;
            let (w, h) = f.logical_size();
            let x = output.x + output.width.saturating_sub(w) as i32 / 2;
            let y = output.y
                + match f.placement {
                    Placement::BottomCenter => output.height.saturating_sub(h + f.margin),
                    Placement::TopCenter => f.margin,
                    Placement::Center => output.height.saturating_sub(h) / 2,
                } as i32;
            batch.push((x, y, w, h, f.width, f.height, f.pixels.as_slice()));
        }
        Self::proxy(&self.connection)?
            .call("Present", &(batch,))
            .map_err(native)
    }
}
