pub(super) type Options = &'static [(&'static str, &'static str)];
pub(super) type Section = (
    &'static str,
    &'static [(&'static str, &'static str, Options)],
);
pub(super) const SECTIONS: &[Section] = &[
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
                &[
                    ("tiny", "Tiny · rápido"),
                    ("small", "Small · equilibrado"),
                    ("base", "Base · mayor capacidad"),
                ],
            ),
            ("mic", "Micrófono", &[]),
            ("models", "Carpeta de modelos", &[]),
            ("partials", "Avances en vivo", &[]),
            ("partial_ms", "Intervalo (ms)", &[]),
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
