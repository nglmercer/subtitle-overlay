# Subtítulos en vivo para Linux

La aplicación de ejemplo incluye una ventana de ajustes en español y un icono de bandeja. Puedes probar la tipografía y el monitor antes de instalar el motor de voz. La ventana usa Qt 6. La biblioteca de Rust y su API de C funcionan de manera independiente.

![Ventana de ajustes en X11](desktop.png)

## Instalación

Desde la raíz del repositorio, con Python 3.11 o posterior y Rust estable, ejecuta los siguientes comandos.

```sh
cargo build --locked --release -p overlay-ffi
python3 -m venv .venv
.venv/bin/pip install -r examples/live-captions/requirements-gui.txt
.venv/bin/python examples/live-captions/install_desktop.py
.venv/bin/python examples/live-captions/live-captions-gui
```

El SDK extraído ya incluye la biblioteca compilada. Omite el primer comando en ese caso. El instalador del menú es opcional. Crea el archivo `io.github.nglmercer.SubtitleOverlay.desktop` en el directorio de aplicaciones del usuario, normalmente `~/.local/share/applications`. El acceso apunta a esta instalación y a su entorno virtual. Mantén ambos en su ubicación. Para quitar el acceso elimina únicamente ese archivo. Busca **Subtítulos en vivo** o **Live Captions** en el menú, según el idioma del escritorio.

## Primera sesión

1. Abre **Pantalla**. Pulsa **Detectar monitores** y elige el monitor y la posición. Deja el sistema gráfico en automático. X11 requiere composición. Wayland requiere Layer Shell o la [extensión de GNOME Shell](../integrations/gnome-shell/README.md).
2. En **Texto** elige la fuente y los colores. La muestra de la ventana está a escala. Pulsa **Vista previa** para comprobar el resultado real en el escritorio con una frase de ejemplo. El texto desaparece tras la duración elegida y permite seguir usando las aplicaciones que tiene debajo.
3. Para usar voz, prepara [Fluid Captions](../examples/live-captions/README.md) y comprueba que Bun y FFmpeg estén disponibles. En **Motor local** selecciona la carpeta que contiene `packages/engine/src/main.ts`. Elige una carpeta de modelos de traducción con permisos de escritura. La aplicación espera encontrar `ctranslate2` dentro.
4. En **Voz y traducción** selecciona el micrófono, el modo y el modelo. La lista de dispositivos se consulta con `pactl`. También puedes escribir el nombre de una fuente de PulseAudio o PipeWire-Pulse. En **Motor local**, pulsa **Descargar o verificar el par de modelos** para comprobar los dos sentidos y obtener de Hugging Face los archivos que falten. Una carpeta existente con archivos corruptos produce un error de verificación. Puedes elegir una carpeta nueva para recuperarte.
5. Pulsa **Guardar** y luego **Iniciar micrófono**. La aplicación indica cuándo recibe audio. Habla en español o inglés y espera al final de cada frase. Para otras lenguas reconocidas o una detección dudosa, conserva el original. La detección se basa en el texto reconocido y puede equivocarse. El modo original funciona sin traducción.
6. Pulsa **Detener micrófono** para terminar o cambiar ajustes. **Revertir** recupera la última configuración guardada. **Salir** cierra la aplicación y la sesión que inició.

## Teclado y accesibilidad

Con la ventana de ajustes activa, **Alt+P** muestra la vista previa con texto de ejemplo y **Ctrl+S** guarda el perfil. La capa de subtítulos nunca registra atajos globales. Los campos y los botones de selección tienen nombres accesibles. Qt anuncia por AT-SPI los cambios de estado de la ventana, sin leer en voz alta las conversaciones.

En el modo bilingüe, el motor mantiene la detección abierta a todos sus idiomas. Solo se solicita una traducción si la transcripción aporta suficientes indicios de español o inglés. Si los parciales de la misma frase muestran idiomas distintos con suficiente confianza, se conserva la transcripción final de Fluid aunque hayas ocultado los parciales. Si Fluid omite palabras o confunde idiomas, la aplicación no puede recuperar el audio perdido a partir del texto.

## Si cambia la pantalla

Al detectar y elegir un monitor, **Guardar** conserva su nombre. Si lo desconectas durante una sesión, la ventana avisa y espera a que vuelva sin enviar el texto al otro monitor. La captura sigue activa. Puedes detenerla desde la ventana o la bandeja. Si el compositor se reinicia, la biblioteca intenta reconectar hasta diez veces y recupera solo los subtítulos vigentes. Si el monitor ya falta al iniciar, vuelve a **Detectar monitores**, elige una salida disponible y guarda el cambio.

## Bandeja

El menú ofrece **Abrir ajustes**, **Iniciar micrófono** o **Detener micrófono**, **Vista previa** y **Salir**. El icono lleva un punto rojo mientras está en marcha el proceso de voz. El estado detalla si está iniciando, capturando o reconectando. Cerrar la ventana con la X la oculta cuando existe bandeja y mantiene la sesión actual. Sin bandeja, cerrar termina la sesión. Si el servicio de bandeja desaparece, la ventana vuelve a mostrarse. En una sesión con `XDG_RUNTIME_DIR`, volver a lanzar la aplicación con el mismo perfil recupera la ventana.

Qt usa [Wayland o XCB para X11](https://doc.qt.io/qt-6/qpa.html). [QSystemTrayIcon](https://doc.qt.io/qt-6/qsystemtrayicon.html) admite StatusNotifierItem sobre D-Bus y XEmbed en X11. La disponibilidad depende del panel del escritorio. En GNOME puede ser necesario instalar [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/) para ver la bandeja. La extensión que dibuja los subtítulos cumple una función independiente.

## Archivo de preferencias

El perfil predeterminado es `$XDG_CONFIG_HOME/subtitle-overlay/config.toml` o `~/.config/subtitle-overlay/config.toml`. Solo se escribe al pulsar **Guardar**. El guardado valida los valores, escribe un archivo temporal privado y reemplaza el anterior en el mismo directorio. El formulario reescribe el TOML completo, incluidos los valores predeterminados, y descarta comentarios. Si no se puede leer el archivo, la ventana pide confirmación antes de reemplazarlo. La CLI rechaza una configuración inválida.

[Ejemplo de TOML](../examples/live-captions/config.example.toml)

| Claves | Valores |
| --- | --- |
| `mic` | `default` o nombre de fuente |
| `mode`, `model` | `bilingual`, `original` o `translation`. Modelos `tiny`, `small` o `base` |
| `partial_ms` | Intervalo de avances de Fluid Captions en el motor local, de 200 a 5000 ms. Un valor bajo puede aumentar el uso de GPU |
| `partials`, `translate_stable_prefix` | Booleanos. El segundo activa traducción parcial experimental |
| `fluid_dir`, `models` | Directorios locales. Se recomienda usar rutas absolutas o con `~/` |
| `backend`, `monitor` | `auto`, `x11`, `wayland` o `gnome`. Monitor `all`, nombre o identificador del backend |
| `placement` | `top_center`, `center` o `bottom_center` |
| `margin`, `max_width` | 0–4096 y 32–8192 píxeles lógicos |
| `ttl_ms`, `max_lines` | 100–60000 ms y 1–16 líneas por bloque. El modo bilingüe necesita al menos dos |
| `family`, `font_size`, `outline_width` | Nombre de familia o cadena vacía, tamaño 6–160 y contorno 0–8 píxeles |
| `foreground`, `translation_color` | Colores `"#RRGGBB"` |

Puedes usar perfiles distintos con `--config RUTA`. La CLI admite además `--no-config`. Los argumentos explícitos tienen prioridad sobre el TOML y solo afectan a esa ejecución. Las preferencias guardan el nombre del micrófono. La activación, las grabaciones, las transcripciones, los archivos de entrada y las conexiones externas quedan fuera del perfil. Abrir la ventana o probar el texto deja el micrófono apagado. Ejecutar la CLI con el motor local inicia la captura salvo que se elija un archivo de entrada. Con `--engine` hace falta indicar expresamente `--mic` o `--file` para enviar audio.

```sh
.venv/bin/python examples/live-captions/live-captions-gui --config ~/.config/subtitle-overlay/charlas.toml
.venv/bin/python examples/live-captions/live-captions --config ~/.config/subtitle-overlay/charlas.toml --mode original
```
