# Subtítulos en vivo para Linux

La aplicación de escritorio está escrita en Rust. GTK4 crea la ventana de ajustes y ksni publica el icono de bandeja. La biblioteca de subtítulos mantiene su propia conexión gráfica y deja pasar los eventos a las aplicaciones de fondo.

![Panel de control](desktop.png)

## Primera sesión

1. Compila e instala [el acceso al menú](../README.md#desktop-application). El acceso abre el binario desde su ubicación actual. Vuelve a ejecutar `install` si lo mueves.
2. Abre **Subtítulos en vivo**. En **Pantalla**, elige el monitor o deja `all`. En X11 activa la composición. En Wayland necesitas Layer Shell o la extensión de GNOME Shell 51.
3. Ajusta los colores, la familia y el tamaño en **Texto**. **Vista previa** o **Alt+P** muestra el resultado real sin usar el micrófono.
4. En **Voz**, selecciona el dispositivo, el modo y el traductor. **Preparar modelos** comprueba los archivos y descarga lo que falte. En modo original solo prepara los modelos de voz. Para las traducciones usa Tiny, Small o Base. Una vez verificados, se pueden usar sin conexión.
5. Pulsa **Guardar** o **Ctrl+S**. Para capturar audio, pulsa **Iniciar micrófono**. La parte superior muestra el texto actual y, cuando corresponde, su traducción. Los dos indicadores muestran el avance de las descargas, la actividad de los motores y el tiempo de la última inferencia en milisegundos.
6. **Detener micrófono** libera la fuente. **Ctrl+Q** cierra la aplicación. Si hay una bandeja compatible, cerrar la ventana la oculta y la captura sigue activa hasta detenerla o salir. Si el panel deja de responder, vuelve a abrir la aplicación desde el menú.

El icono usa StatusNotifierItem sobre D-Bus en X11 y Wayland. Sin un panel compatible se mantienen los controles en la ventana. Los atajos solo funcionan con la ventana de ajustes activa.

## Aceleración de voz

En **Voz → Aceleración de voz**, selecciona **Vulkan · respaldo en CPU** y pulsa **Guardar**. Esta opción requiere [Fluid GGUF y parakeet.cpp](MODELS.md#optional-vulkan-speech). **Preparar modelos** obtiene los archivos ONNX para la CPU y la traducción. Conserva esos archivos aunque uses Vulkan. Al iniciar, el indicador confirma **Fluid Vulkan** o **Fluid CPU**. La GPU solo acelera el reconocimiento.

La aplicación inicia un proceso local de Rust para aislar el controlador gráfico. Si falla, vuelve a procesar la misma frase con ONNX en CPU y sigue en CPU durante esa sesión. El primer cambio puede tardar unos segundos. Detén y reinicia la captura para volver a probar Vulkan. La opción predeterminada sigue siendo CPU.

## Configuración y recarga

El perfil se guarda en `$XDG_CONFIG_HOME/subtitle-overlay/config.toml`, normalmente `~/.config/subtitle-overlay/config.toml`. **Guardar** valida el formulario y reemplaza el archivo de forma atómica. **Revertir** vuelve a leer el perfil guardado. La aplicación escribe todos los ajustes y descarta los comentarios del archivo. Usa `--config RUTA` para elegir otro perfil al iniciar.

Los cambios válidos del formulario se aplican tras 240 ms sin escribir. El panel de muestra refleja el modo, los colores y la familia tipográfica con un tamaño adaptado al panel. Pulsa **Guardar** para conservarlos al salir. Hasta entonces **Revertir** recupera el último perfil guardado. Si no hay archivo, recupera los valores iniciales.

La ventana comprueba el archivo cada 240 ms. Un cambio externo válido reemplaza los valores del formulario, incluidos cambios locales sin guardar. Si falla el análisis del TOML, se conserva la última configuración válida y aparece un aviso. Los cambios de presentación, modo, duración, avances y traductor conservan la captura y la sesión de Fluid. Al cambiar el traductor se recargan sus dos direcciones. Una frase en curso puede quedarse con el original mientras se carga. Cambiar el micrófono, la aceleración de voz o la carpeta de modelos reinicia la sesión de voz y puede interrumpir una frase. Editar el archivo con el micrófono apagado no inicia la captura.

Consulta el [ejemplo de TOML](../examples/live-captions/config.example.toml). Los colores se escriben como `#RRGGBB`. Los tiempos están en milisegundos. `partial_ms` controla el intervalo mínimo entre avances de voz. Para reducir el trabajo de CPU desactiva **Avances en vivo**. En **Solo traducción** se omiten los avances provisionalmente y se espera la frase completa. El original aparece si falta la traducción o si el idioma no se traduce. La preferencia de avances se conserva al volver a otro modo. `ttl_ms` controla cuánto permanece el texto en pantalla. Las traducciones tardías no prolongan ese plazo.

La captura y las traducciones se procesan localmente. La aplicación no persiste las conversaciones. Un programa de captura de pantalla puede incluir tanto la ventana como los subtítulos.
