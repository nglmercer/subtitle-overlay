use super::{fields::*, tr, Config, Panel};
use crate::config::VoiceStyle;
use gtk::{prelude::*, Orientation::*};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::Instant,
};
use subtitle_overlay::Placement;

pub(super) struct Profiles {
    pub master: gtk::CheckButton,
    pub prefix: gtk::CheckButton,
    pub name: gtk::Entry,
    pub original: gtk::Entry,
    pub translated: gtk::Entry,
    pub size: gtk::SpinButton,
    pub position: gtk::ComboBoxText,
    pub target: gtk::ComboBoxText,
    stack: gtk::Stack,
    previous: RefCell<Option<String>>,
    suggested_name: RefCell<String>,
    rows: Panel,
    draft: RefCell<Config>,
    detected: RefCell<BTreeSet<String>>,
    edited: Rc<Cell<Option<Instant>>>,
}

fn title(key: &str) -> String {
    match key {
        "mic" => tr("Microphone", "Micrófono").into(),
        "system" => tr("Remote audio", "Audio remoto").into(),
        _ => {
            let name = key.strip_prefix("speaker:").unwrap_or(key);
            if let Some(n) = name.strip_prefix("Speaker ") {
                format!("{} {n}", tr("Speaker", "Hablante"))
            } else {
                name.to_owned()
            }
        }
    }
}

impl Profiles {
    pub fn new(page: &Panel, edited: Rc<Cell<Option<Instant>>>) -> Rc<Self> {
        let bar = Panel::new(Horizontal, 10);
        let master = gtk::CheckButton::with_label(tr(
            "Show speaker prefixes",
            "Mostrar prefijos de hablante",
        ));
        master.set_hexpand(true);
        bar.append(&master);
        let add = gtk::Button::with_label(tr("New profile", "Nuevo perfil"));
        add.add_css_class("primary");
        bar.append(&add);
        let list = Panel::new(Vertical, 12);
        list.append(&bar);
        let rows = Panel::new(Vertical, 8);
        list.append(&rows);
        hint(&list,tr("Detected speakers appear here. Numbered voices follow the order of each session.","Los hablantes detectados aparecen aquí. La numeración depende del orden de cada sesión."));
        let stack = gtk::Stack::builder()
            .vhomogeneous(false)
            .hhomogeneous(false)
            .build();
        stack.add_named(&list, Some("list"));
        let editor = Panel::new(Vertical, 14);
        let header = Panel::new(Horizontal, 12);
        let done = gtk::Button::with_label(tr("‹  Profiles", "‹  Perfiles"));
        header.append(&done);
        let prefix = gtk::CheckButton::with_label(tr(
            "Show prefix for this voice",
            "Mostrar prefijo para esta voz",
        ));
        header.append(&prefix);
        let cancel = gtk::Button::with_label(tr("Cancel", "Cancelar"));
        header.append(&cancel);
        editor.append(&header);
        let identity = columns(&editor);
        let target = choice(&identity, tr("Assign to", "Asignar a"), &[]);
        let name = gtk::Entry::new();
        name.set_placeholder_text(Some(tr("Display name", "Nombre visible")));
        field(&identity, tr("Display name", "Nombre visible"), &name);
        let colors = columns(&editor);
        let original = color(&colors, tr("Original color", "Color original"));
        let translated = color(&colors, tr("Translation color", "Color de traducción"));
        let layout = columns(&editor);
        let size = stepper(
            &layout,
            tr("Text size (px)", "Tamaño del texto (px)"),
            6,
            160,
            1,
        );
        size.set_digits(1);
        let position = choice(
            &layout,
            tr("Position", "Posición"),
            &[
                ("auto", tr("Use display setting", "Usar ajuste de pantalla")),
                ("top", tr("Top", "Arriba")),
                ("center", tr("Center", "Centro")),
                ("bottom", tr("Bottom", "Abajo")),
            ],
        );
        hint(
            &editor,
            tr(
                "Only unassigned targets are available. Save changes to keep this style.",
                "Solo se ofrecen destinos libres. Guarda los cambios para conservar el estilo.",
            ),
        );
        stack.add_named(&editor, Some("editor"));
        page.append(&stack);
        let manager = Rc::new(Self {
            master,
            prefix,
            name,
            original,
            translated,
            size,
            position,
            target,
            stack,
            previous: Default::default(),
            suggested_name: Default::default(),
            rows,
            draft: Default::default(),
            detected: Default::default(),
            edited,
        });
        let weak = Rc::downgrade(&manager);
        cancel.connect_clicked(move |_| {
            if let Some(manager) = weak.upgrade() {
                manager.stack.set_visible_child_name("list");
                manager.refresh();
                manager.changed();
            }
        });
        let weak = Rc::downgrade(&manager);
        manager.target.connect_changed(move |combo| {
            let Some(manager) = weak.upgrade() else {
                return;
            };
            let key = value(combo);
            if !key.is_empty() && manager.stack.visible_child_name().as_deref() == Some("editor") {
                let previous = manager.suggested_name.replace(title(&key));
                if manager.name.text().as_str() == previous {
                    manager.name.set_text(&title(&key));
                }
            }
        });
        let weak = Rc::downgrade(&manager);
        add.connect_clicked(move |_| {
            if let Some(manager) = weak.upgrade() {
                manager.open(None, None);
            }
        });
        let weak = Rc::downgrade(&manager);
        done.connect_clicked(move |_| {
            if let Some(manager) = weak.upgrade() {
                manager.finish();
            }
        });
        manager
    }

    fn changed(&self) {
        self.edited.set(Some(Instant::now()));
    }
    pub fn selected(&self) -> String {
        if self.stack.visible_child_name().as_deref() == Some("editor") {
            value(&self.target)
        } else {
            String::new()
        }
    }
    pub fn load(self: &Rc<Self>, cfg: &Config) {
        self.draft.replace(cfg.clone());
        self.master.set_active(cfg.show_prefix);
        self.stack.set_visible_child_name("list");
        self.refresh();
    }
    pub fn new_session(self: &Rc<Self>) {
        self.detected.borrow_mut().clear();
        self.refresh();
    }
    pub fn include_speaker(self: &Rc<Self>, name: &str) {
        if self.detected.borrow_mut().insert(format!("speaker:{name}")) {
            self.refresh();
        }
    }
    fn keys(&self) -> Vec<String> {
        let cfg = self.draft.borrow();
        let mut speakers = self.detected.borrow().clone();
        speakers.extend(
            cfg.speakers
                .enrolled
                .keys()
                .map(|name| format!("speaker:{name}")),
        );
        speakers.extend(
            cfg.profiles
                .keys()
                .filter(|key| key.starts_with("speaker:"))
                .cloned(),
        );
        let mut keys = vec!["mic".to_owned(), "system".to_owned()];
        keys.extend(speakers);
        keys
    }
    fn refresh(self: &Rc<Self>) {
        while let Some(row) = self.rows.first_child() {
            self.rows.remove(&row);
        }
        for key in self.keys() {
            let cfg = self.draft.borrow();
            let style = cfg.profile_style(&key);
            let custom = cfg.profiles.contains_key(&key);
            let row = Panel::new(Horizontal, 10);
            row.add_css_class("profile-row");
            let icon = match key.as_str() {
                "mic" => "audio-input-microphone-symbolic",
                "system" => "audio-speakers-symbolic",
                _ => "avatar-default-symbolic",
            };
            row.append(&gtk::Image::from_icon_name(icon));
            let description = Panel::new(Vertical, 3);
            description.set_hexpand(true);
            let name = gtk::Label::builder()
                .label(title(&key))
                .xalign(0.)
                .css_classes(["heading"])
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            description.append(&name);
            let label = if !cfg.show_prefix || !style.show_prefix || style.label.is_empty() {
                tr("No prefix", "Sin prefijo")
            } else {
                &style.label
            };
            let details = gtk::Label::builder()
                .xalign(0.)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["secondary"])
                .build();
            details.set_text(&format!("{label}  ·  {} px", style.font_size));
            description.append(&details);
            row.append(&description);
            for (color, role) in [
                (&style.foreground, tr("Original", "Original")),
                (&style.translation_color, tr("Translation", "Traducción")),
            ] {
                let swatch = gtk::Label::new(None);
                swatch.set_markup(&format!(
                    "<span foreground=\"{color}\" size=\"large\">●</span>"
                ));
                swatch.set_tooltip_text(Some(&format!("{role} · {color}")));
                row.append(&swatch);
            }
            let edit = gtk::Button::with_label(tr("Edit", "Editar"));
            let weak = Rc::downgrade(self);
            let id = key.clone();
            edit.connect_clicked(move |_| {
                if let Some(manager) = weak.upgrade() {
                    manager.open(Some(&id), None);
                }
            });
            row.append(&edit);
            let clone = gtk::Button::from_icon_name("edit-copy-symbolic");
            clone.set_tooltip_text(Some(tr(
                "Clone to another target",
                "Clonar en otro destino",
            )));
            let weak = Rc::downgrade(self);
            clone.connect_clicked(move |_| {
                if let Some(manager) = weak.upgrade() {
                    manager.open(None, Some(&style));
                }
            });
            row.append(&clone);
            let delete = gtk::Button::from_icon_name("user-trash-symbolic");
            delete.set_sensitive(custom);
            delete.set_tooltip_text(Some(tr(
                "Delete custom style",
                "Eliminar estilo personalizado",
            )));
            let weak = Rc::downgrade(self);
            delete.connect_clicked(move |_| {
                if let Some(manager) = weak.upgrade() {
                    manager.remove(&key);
                }
            });
            row.append(&delete);
            self.rows.append(&row);
        }
    }
    pub(super) fn remove(self: &Rc<Self>, key: &str) {
        self.draft.borrow_mut().profiles.remove(key);
        self.refresh();
        self.changed();
    }
    pub(super) fn open(&self, existing: Option<&str>, copy: Option<&VoiceStyle>) {
        let mut keys = self.keys();
        let cfg = self.draft.borrow();
        self.previous.replace(existing.map(String::from));
        self.target.remove_all();
        if let Some(key) = existing {
            self.target.append(Some(key), &title(key));
        }
        {
            keys.retain(|key| Some(key.as_str()) != existing && !cfg.profiles.contains_key(key));
            // Offer just the next unused slot in addition to known voices.
            let mut next = 1;
            while cfg
                .profiles
                .contains_key(&format!("speaker:Speaker {next}"))
            {
                next += 1;
            }
            let slot = format!("speaker:Speaker {next}");
            if Some(slot.as_str()) != existing {
                keys.retain(|key| key != &slot);
                keys.insert(0, slot);
            }
            for key in keys {
                self.target.append(Some(&key), &title(&key));
            }
        }
        self.target.set_sensitive(true);
        self.target.set_active(Some(0));
        let key = value(&self.target);
        self.suggested_name.replace(title(&key));
        let mut profile = copy.cloned().unwrap_or_else(|| cfg.profile_style(&key));
        if existing.is_none() {
            profile.label = title(&key);
        }
        if profile.label.is_empty() {
            profile.label = title(&key);
            profile.show_prefix = false;
        }
        self.prefix.set_active(profile.show_prefix);
        self.name.set_text(&profile.label);
        self.size.set_value(profile.font_size.into());
        self.original.set_text(&profile.foreground);
        self.translated.set_text(&profile.translation_color);
        self.position.set_active_id(Some(match profile.placement {
            Some(Placement::TopCenter) => "top",
            Some(Placement::Center) => "center",
            Some(Placement::BottomCenter) => "bottom",
            None => "auto",
        }));
        self.stack.set_visible_child_name("editor");
        self.changed();
    }
    fn style(&self) -> anyhow::Result<VoiceStyle> {
        let profile = VoiceStyle {
            show_prefix: self.prefix.is_active(),
            label: self.name.text().to_string(),
            foreground: self.original.text().to_string(),
            translation_color: self.translated.text().to_string(),
            font_size: number(&self.size)? as f32,
            placement: match value(&self.position).as_str() {
                "top" => Some(Placement::TopCenter),
                "center" => Some(Placement::Center),
                "bottom" => Some(Placement::BottomCenter),
                _ => None,
            },
        };
        profile.validate()?;
        Ok(profile)
    }
    pub(super) fn finish(self: &Rc<Self>) {
        let Ok(style) = self.style() else {
            self.changed();
            return;
        };
        if let Some(old) = self.previous.take() {
            self.draft.borrow_mut().profiles.remove(&old);
        }
        self.draft
            .borrow_mut()
            .profiles
            .insert(self.selected(), style);
        self.stack.set_visible_child_name("list");
        self.refresh();
        self.changed();
    }
    pub fn read(self: &Rc<Self>, cfg: &mut Config) -> anyhow::Result<()> {
        cfg.show_prefix = self.master.is_active();
        let mut draft = self.draft.borrow_mut();
        cfg.profiles = draft.profiles.clone();
        let key = self.selected();
        if !key.is_empty() {
            if let Some(old) = self.previous.borrow().as_ref() {
                cfg.profiles.remove(old);
            }
            cfg.profiles.insert(key, self.style()?);
        }
        let mut next = cfg.clone();
        next.profiles = std::mem::take(&mut draft.profiles);
        *draft = next;
        drop(draft);
        if self.selected().is_empty() {
            self.refresh();
        }
        Ok(())
    }
}
