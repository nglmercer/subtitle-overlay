//! Static Cairo artwork, sized to the GTK allocation without any animation timer.
use gtk::{
    cairo::{LineCap, LinearGradient, RadialGradient},
    prelude::*,
};

pub fn logo() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .width_request(38)
        .height_request(38)
        .valign(gtk::Align::Center)
        .css_classes(["brand"])
        .build();
    area.set_draw_func(|_, ctx, w, h| {
        ctx.translate(w as f64 / 2., h as f64 / 2.);
        ctx.set_line_cap(LineCap::Round);
        ctx.set_line_width(3.2);
        ctx.set_source_rgb(0.03, 0.17, 0.18);
        for (x, height) in [(-10., 2.), (-5., 6.), (0., 10.), (5., 4.), (10., 1.5)] {
            ctx.move_to(x, -height);
            ctx.line_to(x, height);
            let _ = ctx.stroke();
        }
    });
    area
}

pub fn waves() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_draw_func(|_, ctx, width, height| {
        let w = width as f64;
        let h = height as f64;
        if w < 2. || h < 2. {
            return;
        }
        // Mirror the two bundles of lines, leaving a quiet area behind the text.
        for (right, r, g, b) in [(false, 0.17, 0.96, 0.81), (true, 0.49, 0.56, 1.)] {
            let _ = ctx.save();
            if right {
                ctx.translate(w, 0.);
                ctx.scale(-1., 1.);
            }
            let glow = RadialGradient::new(0., h, 0., 0., h, w * 0.48);
            glow.add_color_stop_rgba(0., r, g, b, 0.22);
            glow.add_color_stop_rgba(1., r, g, b, 0.);
            let _ = ctx.set_source(&glow);
            let _ = ctx.paint();
            let spread = if right { 0.52 } else { 0.44 };
            for index in 0..29 {
                let t = index as f64 / 28.;
                let ink = LinearGradient::new(0., 0., w * spread, 0.);
                let strength = 0.24 + 0.44 * (1. - t);
                ink.add_color_stop_rgba(0., r, g, b, strength);
                ink.add_color_stop_rgba(0.42, r, g, b, strength * 0.57);
                ink.add_color_stop_rgba(1., r, g, b, 0.);
                let _ = ctx.set_source(&ink);
                ctx.set_line_width(0.85);
                let offset = if right { 0.085 } else { 0. };
                ctx.move_to(-1., h * (0.37 + t * 0.5 + offset));
                ctx.curve_to(
                    w * 0.09,
                    h * (0.83 + 0.24 * t),
                    w * (0.12 + t * 0.04),
                    h * (0.37 + offset + 0.69 * t),
                    w * 0.23,
                    h * (0.76 + t * 0.17),
                );
                ctx.curve_to(
                    w * 0.29,
                    h * (0.99 - t * 0.21),
                    w * 0.37,
                    h * (0.74 + t * 0.3),
                    w * spread,
                    h * (0.98 - t * 0.1),
                );
                let _ = ctx.stroke();
            }
            let _ = ctx.restore();
        }
    });
    area
}

pub fn section_icon(page: super::Page) -> gtk::DrawingArea {
    use super::Page;
    use std::f64::consts::{PI, TAU};
    let area = gtk::DrawingArea::builder()
        .width_request(20)
        .height_request(20)
        .valign(gtk::Align::Center)
        .css_classes(["nav-icon"])
        .build();
    area.set_draw_func(move |widget, ctx, _, _| {
        let color = widget.style_context().color();
        ctx.set_source_rgba(
            color.red() as f64,
            color.green() as f64,
            color.blue() as f64,
            color.alpha() as f64,
        );
        ctx.set_line_width(1.65);
        ctx.set_line_cap(LineCap::Round);
        ctx.set_line_join(gtk::cairo::LineJoin::Round);
        let line = |x, y, x2, y2| {
            ctx.move_to(x, y);
            ctx.line_to(x2, y2);
        };
        match page {
            Page::Voice => {
                for (x, h) in [(2., 1.5), (6., 4.5), (10., 8.), (14., 5.5), (18., 2.)] {
                    line(x, 10. - h, x, 10. + h);
                }
            }
            Page::Screen => {
                ctx.rectangle(2., 3., 16., 11.);
                line(10., 14., 10., 17.);
                line(6., 17., 14., 17.);
            }
            Page::Text => {
                line(2., 4., 13., 4.);
                line(7.5, 4., 7.5, 17.);
                line(11., 9., 18., 9.);
                line(14.5, 9., 14.5, 17.);
            }
            Page::Speakers => {
                ctx.arc(8., 6., 3., 0., TAU);
                ctx.new_sub_path();
                ctx.arc(8., 17., 6., PI, TAU);
                ctx.new_sub_path();
                ctx.arc(13., 6., 3., -PI / 2., PI / 2.);
                ctx.new_sub_path();
                ctx.arc(13., 17., 5., -PI / 2., 0.);
            }
            Page::Recognition => {
                ctx.arc(10., 10., 8., 0., TAU);
                for (x, height) in [(6., 1.5), (10., 4.), (14., 2.)] {
                    line(x, 10. - height, x, 10. + height);
                }
            }
            Page::Models => {
                ctx.move_to(10., 2.);
                for (x, y) in [(18., 6.), (10., 10.), (2., 6.)] {
                    ctx.line_to(x, y);
                }
                ctx.close_path();
                for y in [10., 14.] {
                    line(2., y, 10., y + 4.);
                    ctx.line_to(18., y);
                }
            }
            Page::Guide => {
                ctx.arc(10., 10., 8., 0., TAU);
                ctx.new_sub_path();
                ctx.arc(10., 8., 2.3, PI * 1.08, PI * 2.5);
                ctx.line_to(10., 11.4);
                line(10., 14., 10., 14.15);
            }
        }
        let _ = ctx.stroke();
    });
    area
}
