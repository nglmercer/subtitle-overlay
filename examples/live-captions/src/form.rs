use crate::config::Config;
use anyhow::Result;
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

type Options = &'static [(&'static str, &'static str)];
type Section = (
    &'static str,
    &'static [(&'static str, &'static str, Options)],
);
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
            .halign(gtk::Align::Center)
            .build();
        widget.append(&nav);
        widget.append(&tabs);
        let mut fields = HashMap::new();
        let sections: &[Section] = &[
            (
                "Voz",
                &[
                    (
                        "mode",
                        "Mostrar",
                        &[
                            ("bilingual", "Original y traducción"),
                            ("original", "Solo original"),
                            ("translation", "Solo traducción"),
                        ],
                    ),
                    (
                        "model",
                        "Traductor",
                        &[("tiny", "Tiny"), ("small", "Small"), ("base", "Base")],
                    ),
                    (
                        "speech_device",
                        "Aceleración de voz",
                        &[
                            ("cpu", "CPU · ONNX"),
                            ("vulkan", "Vulkan · respaldo en CPU"),
                        ],
                    ),
                    ("mic", "Micrófono", &[]),
                    ("partials", "Avances en vivo", &[]),
                    ("partial_ms", "Intervalo de avances (ms)", &[]),
                    ("models", "Carpeta de modelos", &[]),
                ],
            ),
            (
                "Pantalla",
                &[
                    (
                        "backend",
                        "Sistema gráfico",
                        &[
                            ("auto", "Automático"),
                            ("x11", "X11"),
                            ("wayland", "Wayland"),
                            ("gnome", "GNOME Shell"),
                        ],
                    ),
                    ("monitor", "Monitor", &[]),
                    (
                        "placement",
                        "Posición",
                        &[
                            ("top_center", "Arriba"),
                            ("center", "Centro"),
                            ("bottom_center", "Abajo"),
                        ],
                    ),
                    ("margin", "Margen (px)", &[]),
                    ("ttl_ms", "Duración (ms)", &[]),
                    ("max_width", "Ancho máximo (px)", &[]),
                ],
            ),
            (
                "Texto",
                &[
                    ("family", "Familia tipográfica", &[]),
                    ("font_size", "Tamaño (px)", &[]),
                    ("foreground", "Color original", &[]),
                    ("translation_color", "Color de traducción", &[]),
                    ("outline_width", "Contorno (px)", &[]),
                    ("max_lines", "Máximo de líneas", &[]),
                ],
            ),
        ];
        for (title, rows) in sections {
            let grid = gtk::Grid::builder()
                .column_spacing(16)
                .row_spacing(8)
                .build();
            for (line, (key, label, values)) in rows.iter().enumerate() {
                let label = gtk::Label::builder()
                    .label(*label)
                    .xalign(0.)
                    .width_chars(22)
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
                grid.attach(control, 1, line as i32, 1, 1);
                fields.insert(*key, field);
            }
            tabs.add_titled(&grid, Some(title), title);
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
