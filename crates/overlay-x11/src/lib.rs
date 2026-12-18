use overlay_core::*;
use std::{
    collections::HashMap,
    os::fd::{AsFd, BorrowedFd},
};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        randr::{self, ConnectionExt as _},
        render::ConnectionExt as _,
        shape::{self, ConnectionExt as _},
        xfixes::{self, ConnectionExt as _},
        xproto::*,
        Event,
    },
    rust_connection::RustConnection,
    NONE,
};

pub struct X11 {
    conn: RustConnection,
    root: Window,
    visual: Visualid,
    colormap: Colormap,
    selection: Atom,
    outputs: Vec<OutputInfo>,
    windows: HashMap<(String, String), Window>,
    modern: bool,
}

impl X11 {
    pub fn connect() -> Result<Self> {
        let (conn, screen) =
            x11rb::connect(None).map_err(|e| Error::BackendUnavailable(e.to_string()))?;
        let root = conn.setup().roots[screen].root;
        let selection = conn
            .intern_atom(false, format!("_NET_WM_CM_S{screen}").as_bytes())
            .map_err(native)?
            .reply()
            .map_err(native)?
            .atom;
        let shape = conn
            .shape_query_version()
            .map_err(native)?
            .reply()
            .map_err(native)?;
        if (shape.major_version, shape.minor_version) < (1, 1) {
            return Err(Error::MissingProtocol("SHAPE 1.1".into()));
        }
        conn.xfixes_query_version(5, 0)
            .map_err(native)?
            .reply()
            .map_err(native)?;
        conn.xfixes_select_selection_input(
            root,
            selection,
            xfixes::SelectionEventMask::SET_SELECTION_OWNER
                | xfixes::SelectionEventMask::SELECTION_WINDOW_DESTROY
                | xfixes::SelectionEventMask::SELECTION_CLIENT_CLOSE,
        )
        .map_err(native)?
        .check()
        .map_err(native)?;
        let formats = conn
            .render_query_pict_formats()
            .map_err(native)?
            .reply()
            .map_err(native)?;
        let visual = formats.screens[screen]
            .depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| &d.visuals)
            .find(|v| {
                formats.formats.iter().any(|f| {
                    f.id == v.format
                        && f.direct.alpha_mask == 255
                        && f.direct.alpha_shift == 24
                        && f.direct.red_shift == 16
                        && f.direct.green_shift == 8
                        && f.direct.blue_shift == 0
                })
            })
            .ok_or(Error::TransparencyUnavailable)?
            .visual;
        let colormap = conn.generate_id().map_err(native)?;
        conn.create_colormap(ColormapAlloc::NONE, colormap, root, visual)
            .map_err(native)?
            .check()
            .map_err(native)?;
        let version = conn
            .randr_query_version(1, 5)
            .map_err(native)?
            .reply()
            .map_err(native)?;
        let modern = (version.major_version, version.minor_version) >= (1, 5);
        conn.randr_select_input(
            root,
            randr::NotifyMask::SCREEN_CHANGE
                | randr::NotifyMask::CRTC_CHANGE
                | randr::NotifyMask::OUTPUT_CHANGE,
        )
        .map_err(native)?
        .check()
        .map_err(native)?;
        let mut display = Self {
            conn,
            root,
            visual,
            colormap,
            selection,
            outputs: vec![],
            windows: HashMap::new(),
            modern,
        };
        display.check_compositor()?;
        display.refresh()?;
        Ok(display)
    }
    fn check_compositor(&self) -> Result<()> {
        if self
            .conn
            .get_selection_owner(self.selection)
            .map_err(native)?
            .reply()
            .map_err(native)?
            .owner
            == NONE
        {
            return Err(Error::TransparencyUnavailable);
        }
        Ok(())
    }
    fn refresh(&mut self) -> Result<()> {
        let c = &self.conn;
        let mut outputs = vec![];
        if self.modern {
            for m in c
                .randr_get_monitors(self.root, true)
                .map_err(native)?
                .reply()
                .map_err(native)?
                .monitors
            {
                let name = c
                    .get_atom_name(m.name)
                    .map_err(native)?
                    .reply()
                    .map_err(native)?
                    .name;
                outputs.push(OutputInfo {
                    id: m.name.to_string(),
                    name: String::from_utf8_lossy(&name).into_owned(),
                    x: m.x.into(),
                    y: m.y.into(),
                    width: m.width.into(),
                    height: m.height.into(),
                    primary: m.primary,
                    scale: 1.,
                });
            }
        } else {
            let resources = c
                .randr_get_screen_resources(self.root)
                .map_err(native)?
                .reply()
                .map_err(native)?;
            for crtc in resources.crtcs {
                let info = c
                    .randr_get_crtc_info(crtc, resources.config_timestamp)
                    .map_err(native)?
                    .reply()
                    .map_err(native)?;
                if info.mode == NONE {
                    continue;
                }
                outputs.push(OutputInfo {
                    id: crtc.to_string(),
                    name: format!("CRTC-{crtc}"),
                    x: info.x.into(),
                    y: info.y.into(),
                    width: info.width.into(),
                    height: info.height.into(),
                    primary: false,
                    scale: 1.,
                });
            }
        }
        self.outputs = outputs;
        Ok(())
    }
    fn draw(&mut self, f: &Frame) -> Result<()> {
        let c = &self.conn;
        let output = self
            .outputs
            .iter()
            .find(|o| o.id == f.output)
            .ok_or(Error::OutputUnavailable)?;
        let (w, h) = (f.width as u16, f.height as u16);
        let x = output.x + (output.width as i32 - w as i32) / 2;
        let space = output.height as i32 - h as i32;
        let y = output.y
            + match f.placement {
                Placement::BottomCenter => space - f.margin as i32,
                Placement::Center => space / 2,
                Placement::TopCenter => f.margin as i32,
            };
        let pix = c.generate_id().map_err(native)?;
        c.create_pixmap(32, pix, self.root, w, h)
            .map_err(native)?
            .check()
            .map_err(native)?;
        let gc = c.generate_id().map_err(native)?;
        c.create_gc(gc, pix, &CreateGCAux::new()).map_err(native)?;
        let stride = f.width as usize * 4;
        let rows = (c.maximum_request_bytes() - 64) / stride;
        if rows == 0 {
            return Err(Error::ResourceLimit);
        }
        let swap =
            (c.setup().image_byte_order == ImageOrder::LSB_FIRST) != cfg!(target_endian = "little");
        for (i, chunk) in f.pixels.chunks(rows * stride).enumerate() {
            let mut data = std::borrow::Cow::Borrowed(chunk);
            if swap {
                for p in data.to_mut().as_chunks_mut::<4>().0 {
                    p.reverse()
                }
            }
            c.put_image(
                ImageFormat::Z_PIXMAP,
                pix,
                gc,
                w,
                (chunk.len() / stride) as u16,
                0,
                (i * rows) as i16,
                0,
                32,
                &data,
            )
            .map_err(native)?;
        }
        c.free_gc(gc).map_err(native)?;
        let key = (f.output.clone(), f.id.clone());
        if let Some(&win) = self.windows.get(&key) {
            c.change_window_attributes(
                win,
                &ChangeWindowAttributesAux::new().background_pixmap(pix),
            )
            .map_err(native)?;
            c.configure_window(
                win,
                &ConfigureWindowAux::new()
                    .x(x)
                    .y(y)
                    .width(f.width)
                    .height(f.height),
            )
            .map_err(native)?;
            c.clear_area(false, win, 0, 0, 0, 0).map_err(native)?;
        } else {
            let win = c.generate_id().map_err(native)?;
            let attrs = CreateWindowAux::new()
                .background_pixmap(pix)
                .border_pixel(0)
                .override_redirect(1)
                .colormap(self.colormap);
            c.create_window(
                32,
                win,
                self.root,
                x.try_into().map_err(native)?,
                y.try_into().map_err(native)?,
                w,
                h,
                0,
                WindowClass::INPUT_OUTPUT,
                self.visual,
                &attrs,
            )
            .map_err(native)?
            .check()
            .map_err(native)?;
            c.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                ClipOrdering::UNSORTED,
                win,
                0,
                0,
                &[],
            )
            .map_err(native)?
            .check()
            .map_err(native)?;
            c.map_window(win).map_err(native)?.check().map_err(native)?;
            self.windows.insert(key, win);
        }
        c.free_pixmap(pix).map_err(native)?;
        Ok(())
    }
}
impl Backend for X11 {
    fn name(&self) -> &'static str {
        "x11"
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.conn.stream().as_fd())
    }
    fn outputs(&self) -> &[OutputInfo] {
        &self.outputs
    }
    fn dispatch(&mut self) -> Result<bool> {
        let mut dirty = false;
        while let Some(event) = self.conn.poll_for_event().map_err(native)? {
            match event {
                Event::RandrNotify(_) | Event::RandrScreenChangeNotify(_) => dirty = true,
                Event::XfixesSelectionNotify(_) => self.check_compositor()?,
                Event::Error(e) => return Err(native(format!("{e:?}"))),
                _ => (),
            }
        }
        if dirty {
            self.refresh()?
        }
        Ok(dirty)
    }
    fn present(&mut self, frames: &[Frame]) -> Result<()> {
        self.check_compositor()?;
        for (key, win) in &self.windows {
            if !frames.iter().any(|f| f.output == key.0 && f.id == key.1) {
                self.conn.destroy_window(*win).map_err(native)?;
            }
        }
        self.windows
            .retain(|key, _| frames.iter().any(|f| f.output == key.0 && f.id == key.1));
        for f in frames {
            self.draw(f)?
        }
        self.conn.flush().map_err(native)
    }
}
