use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};
use overlay_core::*;

pub struct Renderer {
    fonts: FontSystem,
    cache: SwashCache,
}
impl Default for Renderer {
    fn default() -> Self {
        Self {
            fonts: FontSystem::new(),
            cache: SwashCache::new(),
        }
    }
}

// Composite straight ARGB paint over a premultiplied destination.
fn paint(dst: &mut u32, color: u32, coverage: u32) {
    let alpha = (color >> 24) * coverage / 255;
    if alpha == 0 {
        return;
    }
    let channel = |shift: u32| {
        (((color >> shift) & 255) * alpha + ((*dst >> shift) & 255) * (255 - alpha) + 127) / 255
    };
    *dst = ((alpha + (*dst >> 24) * (255 - alpha) / 255) << 24)
        | (channel(16) << 16)
        | (channel(8) << 8)
        | channel(0);
}

impl Renderer {
    pub fn render(
        &mut self,
        output: &OutputInfo,
        caption: &Caption,
        default: &CaptionStyle,
        stack: u32,
    ) -> Result<Option<Frame>> {
        caption.validate()?;
        let style = caption.style.as_ref().unwrap_or(default);
        style.validate()?;
        let scale = output.scale;
        if !(0.5..=8.).contains(&scale) {
            return Err(Error::OutputUnavailable);
        }
        let margin = style.margin + stack;
        let width = style
            .max_width
            .min(output.width.saturating_sub(style.margin * 2));
        let available = output.height.saturating_sub(margin);
        if width < 8 || available < 8 || caption.text.trim().is_empty() {
            return Ok(None);
        }
        let radius = (style.outline_width as f32 * scale).round() as i32;
        let shadow = (style.shadow_offset as f32 * scale).round() as i32;
        let pad = radius + if style.shadow >> 24 > 0 { shadow } else { 0 } + 2;
        let w = (width as f32 * scale).round() as i32;
        let mut font = style.font_size * scale;
        let mut line = font * style.line_spacing;
        let max_height = (available as f32 * scale) as i32 - 2 * pad;
        if w <= 2 * pad || max_height < 1 {
            return Ok(None);
        }
        if font > 512. || w > 16384 {
            return Err(Error::ResourceLimit);
        }
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font, line));
        let width_limit = Some((w - 2 * pad) as f32);
        // Shape one additional line to detect overflow, including explicit newlines.
        buffer.set_size(
            &mut self.fonts,
            width_limit,
            Some(line * (style.max_lines + 1) as f32),
        );
        let family = if style.family.is_empty() {
            Family::SansSerif
        } else {
            Family::Name(&style.family)
        };
        let attrs = Attrs::new().family(family).weight(Weight(style.weight));
        let mut parts = Vec::new();
        let mut start = 0;
        for span in &caption.spans {
            if span.start > start {
                parts.push((&caption.text[start..span.start], attrs.clone()));
            }
            parts.push((
                &caption.text[span.start..span.end],
                attrs.clone().color(Color(span.color)),
            ));
            start = span.end;
        }
        parts.push((&caption.text[start..], attrs.clone()));
        let align = match style.alignment {
            Alignment::Center => Align::Center,
            Alignment::Left => Align::Left,
            Alignment::Right => Align::Right,
        };
        buffer.set_rich_text(
            &mut self.fonts,
            parts,
            &attrs,
            Shaping::Advanced,
            Some(align),
        );
        if matches!(style.overflow, Overflow::Shrink) {
            let minimum = style.min_font_size * scale;
            while font > minimum {
                let lines = buffer
                    .layout_runs()
                    .take(style.max_lines as usize + 1)
                    .count();
                if lines <= style.max_lines as usize && lines as f32 * line <= max_height as f32 {
                    break;
                }
                font = (font * 0.9).max(minimum);
                line = font * style.line_spacing;
                buffer.set_metrics_and_size(
                    &mut self.fonts,
                    Metrics::new(font, line),
                    width_limit,
                    Some(line * (style.max_lines + 1) as f32),
                );
            }
        }
        let runs = buffer
            .layout_runs()
            .take(style.max_lines as usize)
            .collect::<Vec<_>>();
        let h = ((runs.len() as f32 * line).ceil() as i32).min(max_height) + 2 * pad;
        // wl_surface buffer scale requires integral logical dimensions.
        let h = if scale.fract() == 0.0 {
            let unit = scale as i32;
            ((h + unit - 1) / unit) * unit
        } else {
            h
        };
        let count = w as usize * h as usize;
        if count > 4_194_304 {
            return Err(Error::ResourceLimit);
        }
        let mut pixels = vec![0u32; count];
        let mut bg = 0;
        paint(&mut bg, style.background, 255);
        pixels.fill(bg);
        let mut ink = Vec::new();
        let mut missing_glyphs = 0;
        for run in runs {
            for glyph in run.glyphs {
                missing_glyphs += usize::from(glyph.glyph_id == 0);
                let g = glyph.physical((0., 0.), 1.);
                let base = glyph.color_opt.unwrap_or(Color(style.foreground));
                self.cache
                    .with_pixels(&mut self.fonts, g.cache_key, base, |dx, dy, c| {
                        let x = g.x + dx + pad;
                        let y = g.y + dy + pad + run.line_y as i32;
                        if (pad..w - pad).contains(&x)
                            && (pad..h - pad).contains(&y)
                            && c.0 >> 24 != 0
                            && ink.len() < count * 2
                        {
                            ink.push((
                                (y * w + x) as usize,
                                (c.0 & 0xffffff) | (base.0 & 0xff000000),
                                c.0 >> 24,
                            ));
                        }
                    });
            }
        }
        if self.cache.image_cache.len() > 2048
            || self
                .cache
                .image_cache
                .values()
                .flatten()
                .map(|im| im.data.len())
                .sum::<usize>()
                > 8 * 1024 * 1024
        {
            self.cache = SwashCache::new()
        }
        if style.shadow >> 24 != 0 {
            for &(i, _, alpha) in &ink {
                paint(
                    &mut pixels[i + (shadow * (w + 1)) as usize],
                    style.shadow,
                    alpha,
                )
            }
        }
        if radius > 0 && style.outline >> 24 != 0 {
            // Dilate the mask in two passes. Cost grows linearly with stroke radius.
            let mut mask = vec![0u8; count];
            for &(i, _, alpha) in &ink {
                for a in &mut mask[i - radius as usize..=i + radius as usize] {
                    *a = (*a).max(alpha as u8)
                }
            }
            for (i, &coverage) in mask.iter().enumerate() {
                if coverage == 0 {
                    continue;
                }
                for dy in -radius..=radius {
                    paint(
                        &mut pixels[(i as i32 + dy * w) as usize],
                        style.outline,
                        coverage as u32,
                    )
                }
            }
        }
        for (i, color, alpha) in ink {
            paint(&mut pixels[i], color, alpha)
        }
        let pixels = pixels.into_iter().flat_map(u32::to_ne_bytes).collect();
        Ok(Some(Frame {
            output: output.id.clone(),
            id: caption.id.clone(),
            placement: caption.placement,
            margin,
            width: w as u32,
            height: h as u32,
            scale,
            pixels: std::sync::Arc::new(pixels),
            missing_glyphs,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the pinned DejaVu and Noto fonts, see docs/RESULTS.md"]
    fn pixel_snapshots() {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let mut db = cosmic_text::fontdb::Database::new();
        for (family, expected) in [
            (
                "DejaVu Sans",
                "6038a160b491e121c1f12c7bccb4a9c8730296e3adc1086a059404ed84b7451c",
            ),
            (
                "Noto Sans CJK JP",
                "b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a",
            ),
            (
                "Noto Color Emoji",
                "15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44",
            ),
        ] {
            let path = Command::new("fc-match")
                .args(["-f", "%{file}", family])
                .output()
                .unwrap();
            let file = String::from_utf8(path.stdout).unwrap();
            let digest = Command::new("sha256sum").arg(&file).output().unwrap();
            assert!(
                digest.stdout.starts_with(expected.as_bytes()),
                "different font: {file}"
            );
            db.load_font_file(file).unwrap();
        }
        db.set_sans_serif_family("DejaVu Sans");
        let mut renderer = Renderer {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            cache: SwashCache::new(),
        };
        let mut screen = OutputInfo {
            id: "out".into(),
            name: "test".into(),
            x: -960,
            y: 0,
            width: 960,
            height: 540,
            scale: 1.,
            primary: false,
        };
        let caption = Caption::new(
            "unicode",
            "Cafe\u{301} שלום 42 مرحبا\n日本語 • español 🐦\nA long phrase that wraps across lines",
        );
        let mut snapshots = Vec::new();
        for (scale, overflow, background) in [
            (1., Overflow::Wrap, 0),
            (1.25, Overflow::Shrink, 0x784f3030),
            (2., Overflow::Shrink, 0),
        ] {
            screen.scale = scale;
            let style = CaptionStyle {
                max_width: 360,
                max_lines: 4,
                weight: 400,
                shadow: 0xb0101010,
                background,
                overflow,
                ..Default::default()
            };
            let f = renderer
                .render(&screen, &caption, &style, 0)
                .unwrap()
                .unwrap();
            assert_eq!(f.missing_glyphs, 0);
            let mut child = Command::new("sha256sum")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut input = child.stdin.take().unwrap();
            input.write_all(&f.width.to_le_bytes()).unwrap();
            input.write_all(&f.height.to_le_bytes()).unwrap();
            input.write_all(&f.pixels).unwrap();
            drop(input);
            let digest = child.wait_with_output().unwrap();
            snapshots.push(String::from_utf8(digest.stdout[..64].to_vec()).unwrap());
        }
        let unsupported = Caption::new("missing", "\u{10fffd}");
        assert!(
            renderer
                .render(&screen, &unsupported, &Default::default(), 0)
                .unwrap()
                .unwrap()
                .missing_glyphs
                > 0
        );
        assert_eq!(
            snapshots,
            [
                "d4f1ef9415fbce4862f7de4efd505715a6a51824746340974b67ec44e4e9365e",
                "c06c7daa17fdf571acc55d4f4698ba68d2e42d788f3fad83e72a0acd8b4246a9",
                "7181215afc17099557f6a945be0ac143a6d4c0d73e832b8eeb059dbb71f097ce"
            ]
        );
    }

    #[test]
    fn translation_colors_and_layout() {
        let mut renderer = Renderer::default();
        let mut screen = OutputInfo {
            id: "out".into(),
            name: "Demo".into(),
            x: -960,
            y: 0,
            width: 960,
            height: 540,
            scale: 1.0,
            primary: false,
        };
        let mut c = Caption::new("a", "Buenos días\nGood morning");
        c.spans.push(Span {
            start: "Buenos días\n".len(),
            end: c.text.len(),
            color: 0xff91e7ff,
        });
        let style = CaptionStyle {
            shadow: 0x78000000,
            shadow_offset: 3,
            ..CaptionStyle::default()
        };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            screen.scale = scale;
            let frame = renderer.render(&screen, &c, &style, 0).unwrap().unwrap();
            let (w, h) = frame.logical_size();
            assert_eq!(w, 864);
            assert!((96..=105).contains(&h));
            let (upper, lower) = frame
                .pixels
                .split_at((frame.height / 2 * frame.width * 4) as usize);
            assert!(upper
                .as_chunks::<4>()
                .0
                .contains(&0xffffffffu32.to_ne_bytes()));
            assert!(lower
                .as_chunks::<4>()
                .0
                .contains(&0xff91e7ffu32.to_ne_bytes()));
            assert!(!upper
                .as_chunks::<4>()
                .0
                .contains(&0xff91e7ffu32.to_ne_bytes()));
            assert!(frame.pixels.as_chunks::<4>().0.iter().all(|px| {
                let [a, r, g, b] = u32::from_ne_bytes(*px).to_be_bytes();
                r <= a && g <= a && b <= a
            }));
        }
        c.text = "long sentence ".repeat(300);
        c.spans.clear();
        let wrapped = CaptionStyle {
            max_width: 240,
            max_lines: 2,
            overflow: Overflow::Shrink,
            ..style
        };
        let frame = renderer.render(&screen, &c, &wrapped, 0).unwrap().unwrap();
        assert!(frame.logical_size().1 < 60);
        assert!(renderer
            .render(&screen, &c, &wrapped, 540)
            .unwrap()
            .is_none());
    }

    #[test]
    fn unicode_and_alpha() {
        let mut renderer = Renderer::default();
        let out = OutputInfo {
            id: "1".into(),
            name: "test".into(),
            x: 0,
            y: 0,
            width: 800,
            height: 600,
            scale: 1.25,
            primary: true,
        };
        let mut c = Caption::new("a", "¡Hola! مرحبا 日本語 e\u{301} 🐦");
        let style = CaptionStyle::default();
        let frame = renderer.render(&out, &c, &style, 0).unwrap().unwrap();
        assert_eq!(
            frame.pixels.len(),
            (frame.width * frame.height * 4) as usize
        );
        assert!(frame.pixels.as_chunks::<4>().0.contains(&[255; 4]));
        assert_eq!(&frame.pixels[..4], &[0; 4]);
        assert_eq!(
            frame.pixels,
            renderer
                .render(&out, &c, &style, 0)
                .unwrap()
                .unwrap()
                .pixels
        );
        c.spans.push(Span {
            start: 1,
            end: 4,
            color: 0,
        });
        assert!(c.validate().is_err());
    }
}
