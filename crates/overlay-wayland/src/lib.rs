use overlay_core::*;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{
        slot::{Slot, SlotPool},
        Shm, ShmHandler,
    },
};
use std::{
    collections::HashMap,
    os::fd::{AsFd, BorrowedFd},
    sync::{Arc, Weak},
};
use wayland_client::{
    backend::WaylandError,
    delegate_noop,
    globals::registry_queue_init,
    protocol::{wl_output::Transform, wl_output::WlOutput, wl_shm::Format, wl_surface::WlSurface},
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::wp::{
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

type Key = (String, String);
struct Surface {
    layer: LayerSurface,
    last: Option<(Weak<Vec<u8>>, u32)>,
    configured: Option<(u32, u32)>,
    viewport: Option<WpViewport>,
    fractional: Option<WpFractionalScaleV1>,
}
impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(v) = &self.viewport {
            v.destroy()
        }
        if let Some(f) = &self.fractional {
            f.destroy()
        }
    }
}
struct State {
    registry: RegistryState,
    outputs: OutputState,
    shm: Shm,
    surfaces: HashMap<Key, Surface>,
    dirty: bool,
    scales: HashMap<String, f32>,
}
pub struct Wayland {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
    compositor: CompositorState,
    shell: LayerShell,
    scale: Option<(WpViewporter, WpFractionalScaleManagerV1)>,
    pool: SlotPool,
    // A slot outlives the surface if a compositor still holds its buffer.
    in_flight: Vec<(Key, Slot)>,
    deferred: bool,
    outputs: Vec<OutputInfo>,
    objects: HashMap<String, WlOutput>,
}
impl Wayland {
    pub fn connect() -> Result<Self> {
        let conn =
            Connection::connect_to_env().map_err(|e| Error::BackendUnavailable(e.to_string()))?;
        let (globals, mut queue) = registry_queue_init(&conn).map_err(native)?;
        let qh = queue.handle();
        let compositor = CompositorState::bind(&globals, &qh).map_err(native)?;
        let shell = LayerShell::bind(&globals, &qh)
            .map_err(|_| Error::MissingProtocol("zwlr_layer_shell_v1".into()))?;
        let shm = Shm::bind(&globals, &qh).map_err(native)?;
        let pool = SlotPool::new(4096, &shm).map_err(native)?;
        let scale = globals
            .bind(&qh, 1..=1, ())
            .ok()
            .zip(globals.bind(&qh, 1..=1, ()).ok());
        let mut state = State {
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            shm,
            surfaces: HashMap::new(),
            dirty: false,
            scales: HashMap::new(),
        };
        queue.roundtrip(&mut state).map_err(native)?;
        queue.roundtrip(&mut state).map_err(native)?;
        let mut display = Self {
            conn,
            queue,
            state,
            compositor,
            shell,
            scale,
            pool,
            in_flight: Vec::new(),
            deferred: false,
            outputs: vec![],
            objects: HashMap::new(),
        };
        display.refresh();
        Ok(display)
    }
    fn refresh(&mut self) {
        self.outputs.clear();
        self.objects.clear();
        for object in self.state.outputs.outputs() {
            let Some(info) = self.state.outputs.info(&object) else {
                continue;
            };
            let id = info.id.to_string();
            let scale = info.scale_factor.max(1);
            let Some((width, height)) = info.logical_size.or_else(|| {
                info.modes.iter().find(|m| m.current).map(|m| {
                    let (w, h) = m.dimensions;
                    match info.transform {
                        Transform::_90
                        | Transform::_270
                        | Transform::Flipped90
                        | Transform::Flipped270 => (h / scale, w / scale),
                        _ => (w / scale, h / scale),
                    }
                })
            }) else {
                continue;
            };
            if width <= 0 || height <= 0 {
                continue;
            }
            let (x, y) = info.logical_position.unwrap_or(info.location);
            self.outputs.push(OutputInfo {
                name: info.name.unwrap_or_else(|| id.clone()),
                x,
                y,
                width: width as u32,
                height: height as u32,
                scale: self.state.scales.get(&id).copied().unwrap_or(scale as f32),
                primary: false,
                id: id.clone(),
            });
            self.objects.insert(id, object);
        }
        self.state
            .scales
            .retain(|id, _| self.objects.contains_key(id));
        self.state.dirty = false;
    }
    fn create(&self, f: &Frame) -> Result<Surface> {
        let qh = self.queue.handle();
        let output = self
            .objects
            .get(&f.output)
            .ok_or(Error::OutputUnavailable)?;
        let surface = self.compositor.create_surface(&qh);
        let empty = Region::new(&self.compositor).map_err(native)?;
        surface.set_input_region(Some(empty.wl_region()));
        surface.set_opaque_region(Some(empty.wl_region()));
        let (viewport, fractional) = if let Some((v, s)) = &self.scale {
            (
                Some(v.get_viewport(&surface, &qh, ())),
                Some(s.get_fractional_scale(&surface, &qh, f.output.clone())),
            )
        } else {
            (None, None)
        };
        let layer = self.shell.create_layer_surface(
            &qh,
            surface,
            Layer::Overlay,
            Some("subtitle-overlay"),
            Some(output),
        );
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        Ok(Surface {
            layer,
            configured: None,
            last: None,
            viewport,
            fractional,
        })
    }
}
impl Backend for Wayland {
    fn name(&self) -> &'static str {
        "wayland"
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.conn.as_fd())
    }
    fn outputs(&self) -> &[OutputInfo] {
        &self.outputs
    }
    fn dispatch(&mut self) -> Result<bool> {
        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Ok(_) => (),
                Err(WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                Err(e) => return Err(native(e)),
            }
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(native)?;
        self.conn.flush().map_err(native)?;
        let dirty = self.state.dirty;
        if dirty {
            self.refresh()
        }
        let before = self.in_flight.len();
        self.in_flight.retain(|(_, slot)| slot.has_active_buffers());
        Ok(dirty || (self.deferred && self.in_flight.len() < before))
    }
    fn present(&mut self, frames: &[Frame]) -> Result<()> {
        self.state
            .surfaces
            .retain(|key, _| frames.iter().any(|f| key.0 == f.output && key.1 == f.id));
        self.deferred = false;
        let mut busy_bytes = self.in_flight.iter().map(|(_, s)| s.len()).sum::<usize>();
        for f in frames {
            let key = (f.output.clone(), f.id.clone());
            let new = !self.state.surfaces.contains_key(&key);
            if new {
                self.state.surfaces.insert(key.clone(), self.create(f)?);
            }
            let surface = self.state.surfaces.get_mut(&key).unwrap();
            let pixels = Arc::downgrade(&f.pixels);
            if surface
                .last
                .as_ref()
                .is_some_and(|(last, margin)| last.ptr_eq(&pixels) && *margin == f.margin)
            {
                continue;
            }
            // Wait for release rather than growing the pool for every partial.
            // The next dispatch will render only the latest unexpired snapshot.
            if surface.configured.is_some()
                && (self.in_flight.iter().filter(|(k, _)| k == &key).count() >= 2
                    || busy_bytes + f.pixels.len().next_multiple_of(64) > 128 * 1024 * 1024)
            {
                self.deferred = true;
                continue;
            }
            let layer = &surface.layer;
            let wl = layer.wl_surface();
            let (w, h) = f.logical_size();
            layer.set_size(w, h);
            let m = f.margin as i32;
            let (anchor, top, bottom) = match f.placement {
                Placement::TopCenter => (Anchor::TOP, m, 0),
                Placement::BottomCenter => (Anchor::BOTTOM, 0, m),
                Placement::Center => (Anchor::empty(), 0, 0),
            };
            layer.set_anchor(anchor);
            layer.set_margin(top, 0, bottom, 0);
            if surface.configured.is_none() {
                if new {
                    layer.commit()
                }
                continue;
            }
            if let Some(viewport) = &surface.viewport {
                viewport.set_destination(w as i32, h as i32);
            } else {
                wl.set_buffer_scale(f.scale as i32)
            }
            if self.pool.len() > 128 * 1024 * 1024 {
                return Err(Error::ResourceLimit);
            }
            let (buffer, canvas) = self
                .pool
                .create_buffer(
                    f.width as i32,
                    f.height as i32,
                    f.width as i32 * 4,
                    Format::Argb8888,
                )
                .map_err(native)?;
            // SlotPool may round the backing slot up for alignment.
            canvas[..f.pixels.len()].copy_from_slice(&f.pixels);
            buffer.attach_to(wl).map_err(native)?;
            let slot = buffer.slot();
            busy_bytes += slot.len();
            self.in_flight.push((key, slot));
            surface.last = Some((pixels, f.margin));
            wl.damage(0, 0, i32::MAX, i32::MAX);
            layer.commit();
        }
        self.conn.flush().map_err(native)
    }
}
impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.surfaces.retain(|_, s| &s.layer != layer);
        self.dirty = true;
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        c: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(s) = self.surfaces.values_mut().find(|s| &s.layer == layer) {
            if s.configured.replace(c.new_size) != Some(c.new_size) {
                s.last = None;
                self.dirty = true
            }
        }
    }
}
impl Dispatch<WpFractionalScaleV1, String> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        id: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let factor = scale as f32 / 120.;
            if state.scales.insert(id.clone(), factor) != Some(factor) {
                state.dirty = true
            }
        }
    }
}
impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.dirty = true
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.dirty = true
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.dirty = true
    }
}
impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
        self.dirty = true
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
        self.dirty = true
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}
impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}
delegate_noop!(State: ignore WpViewporter);
delegate_noop!(State: ignore WpViewport);
delegate_noop!(State: ignore WpFractionalScaleManagerV1);
delegate_compositor!(State);
delegate_shm!(State);
delegate_output!(State);
delegate_registry!(State);
delegate_layer!(State);
