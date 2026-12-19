use crate::config::Config;
use anyhow::Result;
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

mod fields;
use fields::{Options, SECTIONS};

enum Field {
    Input(gtk::Entry),
    Choice(gtk::ComboBoxText, Options),
    Toggle(gtk::Switch),
}
pub struct Form {
    fields: HashMap<&'static str, Field>,
    pub widget: Panel,
    edited: Rc<Cell<Option<Instant>>>,
}
impl Form {
    pub fn build() -> Self {
        let widget = Panel::new(Vertical, 12);
        let tabs = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .vhomogeneous(false)
            .build();
        let nav = gtk::StackSwitcher::builder()
            .stack(&tabs)
            .halign(gtk::Align::Fill)
            .hexpand(true)
            .build();
        widget.add_css_class("settings");
        widget.append(&nav);
        widget.append(&tabs);
        let mut fields = HashMap::new();
        for (title, rows) in SECTIONS {
            let grid = gtk::Grid::builder()
                .column_spacing(20)
                .row_spacing(8)
                .build();
            for (line, (key, label, values)) in rows.iter().enumerate() {
                let label = gtk::Label::builder()
                    .label(*label)
                    .xalign(0.)
                    .width_chars(23)
                    .build();
                let field = if *key == "partials" {
                    Field::Toggle(gtk::Switch::builder().halign(gtk::Align::Start).build())
                } else if !values.is_empty() {
                    let list = gtk::ComboBoxText::new();
                    for (id, name) in *values {
                        list.append(Some(id), name);
                    }
                    Field::Choice(list, values)
                } else if matches!(*key, "monitor" | "mic") {
                    Field::Choice(gtk::ComboBoxText::with_entry(), &[])
                } else {
                    let input = gtk::Entry::new();
                    if *key == "family" {
                        input.set_placeholder_text(Some("Del sistema"));
                    }
                    Field::Input(input)
                };
                let control: &gtk::Widget = match &field {
                    Field::Choice(c, _) => c.upcast_ref(),
                    Field::Toggle(c) => c.upcast_ref(),
                    Field::Input(c) => c.upcast_ref(),
                };
                control.set_hexpand(true);
                label.set_mnemonic_widget(Some(control));
                control.update_property(&[gtk::accessible::Property::Label(label.text().as_str())]);
                grid.attach(&label, 0, line as i32, 1, 1);
                if *key == "models" {
                    let row = Panel::new(Horizontal, 8);
                    row.append(control);
                    let choose = gtk::Button::from_icon_name("folder-open-symbolic");
                    choose.set_tooltip_text(Some("Elegir carpeta de modelos"));
                    let entry = control.clone().downcast::<gtk::Entry>().unwrap();
                    choose.connect_clicked(move |btn| {
                        let window = btn
                            .root()
                            .and_then(|root| root.downcast::<gtk::Window>().ok());
                        let dialog = gtk::FileChooserNative::new(
                            Some("Carpeta de modelos"),
                            window.as_ref(),
                            gtk::FileChooserAction::SelectFolder,
                            Some("Elegir"),
                            Some("Cancelar"),
                        );
                        let _ = dialog.set_current_folder(Some(&gtk::gio::File::for_path(
                            entry.text().as_str(),
                        )));
                        let field = entry.clone();
                        dialog.connect_response(move |dialog, response| {
                            if response == gtk::ResponseType::Accept {
                                if let Some(folder) = dialog.file().and_then(|f| f.path()) {
                                    field.set_text(&folder.to_string_lossy());
                                }
                            }
                            dialog.destroy();
                        });
                        dialog.show();
                    });
                    row.append(&choose);
                    grid.attach(&row, 1, line as i32, 1, 1);
                } else if matches!(*key, "foreground" | "translation_color") {
                    let row = Panel::new(Horizontal, 8);
                    row.append(control);
                    let picker = gtk::ColorButton::builder()
                        .title(label.text())
                        .use_alpha(false)
                        .build();
                    let entry = control.clone().downcast::<gtk::Entry>().unwrap();
                    let swatch = picker.downgrade();
                    entry.connect_changed(move |field| {
                        if let (Some(p), Ok(color)) =
                            (swatch.upgrade(), gtk::gdk::RGBA::parse(field.text()))
                        {
                            p.set_rgba(&color);
                        }
                    });
                    picker.connect_color_set(move |p| {
                        let c = p.rgba();
                        let byte = |v: f32| (v * 255.).round() as u8;
                        entry.set_text(&format!(
                            "#{:02x}{:02x}{:02x}",
                            byte(c.red()),
                            byte(c.green()),
                            byte(c.blue())
                        ));
                    });
                    row.append(&picker);
                    grid.attach(&row, 1, line as i32, 1, 1);
                } else {
                    grid.attach(control, 1, line as i32, 1, 1);
                }
                fields.insert(*key, field);
            }
            let page = Panel::new(Vertical, 10);
            page.append(&grid);
            let hint = match *title {
                "Voz" => "Aceleración automática con Vulkan o CPU. «Solo traducción» espera la frase completa.",
                "Pantalla" => "Usa all para todas las pantallas. Alt+P prueba la posición sin activar el micrófono.",
                _ => "Usa el selector de color o escribe un valor hexadecimal. Los cambios se ven al instante.",
            };
            page.append(
                &gtk::Label::builder()
                    .label(hint)
                    .css_classes(["hint"])
                    .wrap(true)
                    .xalign(0.)
                    .build(),
            );
            tabs.add_titled(&page, Some(title), title);
        }
        let edited = Rc::new(Cell::new(None));
        for field in fields.values() {
            let pending = edited.clone();
            let notify = move || pending.set(Some(Instant::now()));
            match field {
                Field::Input(e) => {
                    e.connect_changed(move |_| notify());
                }
                Field::Toggle(b) => {
                    b.connect_active_notify(move |_| notify());
                }
                Field::Choice(c, _) => {
                    c.connect_changed(move |_| notify());
                }
            }
        }
        Self {
            fields,
            widget,
            edited,
        }
    }
    pub fn pending(&self) -> bool {
        if self
            .edited
            .get()
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(240))
        {
            self.edited.set(None);
            true
        } else {
            false
        }
    }
    pub fn reset(&self) {
        self.edited.set(None);
    }
    pub fn partial_controls(&self, cfg: &Config) {
        if let Some(Field::Choice(model, _)) = self.fields.get("model") {
            model.set_sensitive(cfg.mode != "original");
        }
        let show = cfg.mode != "translation";
        if let Some(Field::Toggle(toggle)) = self.fields.get("partials") {
            toggle.set_sensitive(show);
            toggle
                .set_tooltip_text((!show).then_some("Solo traducción espera a la frase completa"));
        }
        if let Some(Field::Input(input)) = self.fields.get("partial_ms") {
            input.set_sensitive(show && cfg.partials);
        }
    }
    pub fn choices(&self, key: &str, list: &[String]) {
        if let Some(Field::Choice(combo, _)) = self.fields.get(key) {
            let pending = self.edited.get();
            let current = combo.active_text().unwrap_or_default();
            combo.remove_all();
            for name in list {
                combo.append_text(name)
            }
            if let Some(entry) = combo.child().and_then(|w| w.downcast::<gtk::Entry>().ok()) {
                entry.set_text(&current);
            }
            self.edited.set(pending);
        }
    }
    pub fn load(&self, c: &Config) {
        let table = toml::Table::try_from(c).unwrap();
        for (key, field) in &self.fields {
            let value = &table[*key];
            let text = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            match field {
                Field::Toggle(b) => b.set_active(c.partials),
                Field::Input(e) => e.set_text(&text),
                Field::Choice(combo, options) => {
                    if options.is_empty() {
                        if let Some(e) = combo.child().and_then(|w| w.downcast::<gtk::Entry>().ok())
                        {
                            e.set_text(&text);
                        }
                    } else {
                        combo.set_active_id(Some(&text));
                    }
                }
            }
        }
        self.partial_controls(c);
        self.reset();
    }
    pub fn read(&self) -> Result<Config> {
        let mut table = toml::Table::try_from(Config::default())?;
        for (key, field) in &self.fields {
            let value = match field {
                Field::Toggle(b) => toml::Value::Boolean(b.is_active()),
                Field::Choice(c, opts) => toml::Value::String(
                    if opts.is_empty() {
                        c.active_text()
                    } else {
                        c.active_id()
                    }
                    .unwrap_or_default()
                    .to_string(),
                ),
                Field::Input(e) => {
                    let text = e.text();
                    match &table[*key] {
                        toml::Value::Integer(_) => toml::Value::Integer(text.parse()?),
                        toml::Value::Float(_) => toml::Value::Float(text.parse()?),
                        _ => toml::Value::String(text.to_string()),
                    }
                }
            };
            table.insert(key.to_string(), value);
        }
        Config::parse(&toml::to_string(&table)?)
    }
}
