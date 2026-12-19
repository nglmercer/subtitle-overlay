use crate::i18n::tr;
use gtk::{prelude::*, Box as Panel, Orientation::*};

pub(super) fn page(stack: &gtk::Stack, name: &str) -> Panel {
    let page = Panel::new(Vertical, 16);
    page.add_css_class("config-page");
    page.set_valign(gtk::Align::Start);
    stack.add_named(&page, Some(name));
    page
}

pub(super) fn columns(page: &Panel) -> Panel {
    let row = Panel::new(Horizontal, 16);
    row.set_homogeneous(true);
    page.append(&row);
    row
}

pub(super) fn field(parent: &Panel, title: &str, widget: &impl IsA<gtk::Widget>) -> Panel {
    let group = Panel::new(Vertical, 7);
    let label = gtk::Label::builder()
        .label(title)
        .xalign(0.)
        .wrap(true)
        .css_classes(["field-label"])
        .build();
    label.set_mnemonic_widget(Some(widget));
    widget
        .as_ref()
        .update_property(&[gtk::accessible::Property::Label(title)]);
    group.append(&label);
    group.append(widget);
    parent.append(&group);
    group
}

pub(super) fn hint(parent: &Panel, text: &str) -> gtk::Label {
    let hint = gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .wrap(true)
        .css_classes(["field-note"])
        .build();
    parent.append(&hint);
    hint
}

/// Grouped toggle buttons expose the choices without opening a menu.
pub(super) fn segments(
    page: &Panel,
    title: &str,
    names: [&str; 3],
    position: bool,
) -> [gtk::ToggleButton; 3] {
    let row = Panel::new(Horizontal, 4);
    row.add_css_class("segments");
    row.set_homogeneous(true);
    let buttons = std::array::from_fn(|index| {
        let button = gtk::ToggleButton::new();
        let content = Panel::new(Horizontal, 8);
        content.set_halign(gtk::Align::Center);
        if position {
            let monitor = gtk::DrawingArea::builder()
                .content_width(22)
                .content_height(18)
                .valign(gtk::Align::Center)
                .build();
            monitor.set_draw_func(move |area, cr, _, _| {
                let color = area.style_context().color();
                cr.set_source_rgba(
                    color.red() as f64,
                    color.green() as f64,
                    color.blue() as f64,
                    0.8,
                );
                cr.set_line_width(1.4);
                cr.set_line_join(gtk::cairo::LineJoin::Round);
                cr.rectangle(1., 2., 20., 14.);
                let _ = cr.stroke();
                cr.set_line_cap(gtk::cairo::LineCap::Round);
                cr.set_line_width(2.);
                let y = 5. + 4. * index as f64;
                cr.move_to(6., y);
                cr.line_to(16., y);
                let _ = cr.stroke();
            });
            content.append(&monitor);
        }
        let label = gtk::Label::builder()
            .label(names[index])
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        content.append(&label);
        button.set_child(Some(&content));
        button.update_property(&[gtk::accessible::Property::Label(names[index])]);
        row.append(&button);
        button
    });
    for button in &buttons[1..] {
        button.set_group(Some(&buttons[0]));
    }
    field(page, title, &row);
    buttons
}

pub(super) fn stepper(
    parent: &Panel,
    title: &str,
    min: u32,
    max: u32,
    step: u32,
) -> gtk::SpinButton {
    let input = gtk::SpinButton::with_range(min.into(), max.into(), step.into());
    input.set_numeric(true);
    input.set_update_policy(gtk::SpinButtonUpdatePolicy::IfValid);
    input.set_width_chars(4);
    input.set_hexpand(true);
    field(parent, title, &input);
    input
}

/// A typed value may still be in the inner text widget when Ctrl+S runs.
/// Keep the original precision of a TOML font size when the displayed value is unchanged.
pub(super) fn number(spin: &gtk::SpinButton) -> anyhow::Result<f64> {
    let text = spin.text().replace(',', ".");
    if text == format!("{:.*}", spin.digits() as usize, spin.value()) {
        return Ok(spin.value());
    }
    let (low, high) = spin.range();
    text.parse()
        .ok()
        .filter(|v| (low..=high).contains(v))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "{} {}–{}",
                tr("Allowed range", "Rango permitido"),
                low,
                high
            )
        })
}

pub(super) fn choice(parent: &Panel, title: &str, options: &[(&str, &str)]) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::new();
    for (id, name) in options {
        combo.append(Some(id), name);
    }
    field(parent, title, &combo);
    combo
}

/// Keep stable IDs for the translated defaults, and accept manually entered device names.
pub(super) fn editable(parent: &Panel, title: &str) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::with_entry();
    entry(&combo).set_width_chars(8);
    field(parent, title, &combo);
    combo
}

pub(super) fn entry(combo: &gtk::ComboBoxText) -> gtk::Entry {
    combo
        .child()
        .and_downcast::<gtk::Entry>()
        .expect("ComboBoxText::with_entry")
}

pub(super) fn set_editable(combo: &gtk::ComboBoxText, value: &str) {
    if !combo.set_active_id(Some(value)) {
        entry(combo).set_text(value);
    }
}

pub(super) fn value(combo: &gtk::ComboBoxText) -> String {
    combo
        .active_id()
        .or_else(|| combo.active_text())
        .unwrap_or_default()
        .to_string()
}

pub(super) fn color(parent: &Panel, title: &str) -> gtk::Entry {
    let row = Panel::new(Horizontal, 8);
    let picker = gtk::ColorButton::builder()
        .title(title)
        .use_alpha(false)
        .build();
    picker.set_tooltip_text(Some(title));
    let input = gtk::Entry::builder()
        .width_chars(8)
        .placeholder_text("#RRGGBB")
        .hexpand(true)
        .build();
    input.update_property(&[gtk::accessible::Property::Label(title)]);
    let swatch = picker.downgrade();
    input.connect_changed(move |field| {
        let text = field.text();
        if let (Some(p), Ok(color)) = (swatch.upgrade(), gtk::gdk::RGBA::parse(&text)) {
            p.set_rgba(&color);
        }
    });
    let target = input.clone();
    picker.connect_color_set(move |p| {
        let c = p.rgba();
        let byte = |v: f32| (v * 255.).round() as u8;
        target.set_text(&format!(
            "#{:02x}{:02x}{:02x}",
            byte(c.red()),
            byte(c.green()),
            byte(c.blue())
        ));
    });
    row.append(&picker);
    row.append(&input);
    field(parent, title, &row);
    input
}

pub(super) fn directory(page: &Panel) -> gtk::Entry {
    let row = Panel::new(Horizontal, 8);
    let title = tr("Model folder", "Carpeta de modelos");
    let input = gtk::Entry::builder().hexpand(true).build();
    input.update_property(&[gtk::accessible::Property::Label(title)]);
    let choose = gtk::Button::with_label(tr("Browse…", "Examinar…"));
    let target = input.clone();
    choose.connect_clicked(move |button| {
        let window = button.root().and_downcast::<gtk::Window>();
        let dialog = gtk::FileChooserNative::new(
            Some(title),
            window.as_ref(),
            gtk::FileChooserAction::SelectFolder,
            Some(tr("Select", "Elegir")),
            Some(tr("Cancel", "Cancelar")),
        );
        let _ = dialog.set_current_folder(Some(&gtk::gio::File::for_path(target.text().as_str())));
        let field = target.clone();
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
    row.append(&input);
    row.append(&choose);
    field(page, title, &row);
    input
}
