# Subtítulos en vivo para Linux

La aplicación de escritorio está escrita en Rust. GTK4 crea la ventana de ajustes y ksni publica el icono de bandeja. La biblioteca de subtítulos mantiene su propia conexión gráfica y deja pasar los eventos a las aplicaciones de fondo.

![Panel de control](desktop.png)

## Primera sesión

1. Compila e instala [el acceso al menú](../README.md#desktop-application). El acceso abre el binario desde su ubicación actual. Vuelve a ejecutar `install` si lo mueves.
2. Abre **Subtítulos en vivo** o **Live Captions**. Si falta el perfil o algún modelo, verás la guía. Elige **ES** abajo a la izquierda para usar español.
3. Pulsa **Elegir entrada**. En **Voz**, selecciona el micrófono, qué mostrar y el modelo de traducción. Tiny es el más rápido. También puedes elegir Small o Base. Para cambiar la carpeta, entra en **Modelos → Examinar…**.
4. Vuelve a **Guía** con **F1** y pulsa **Preparar y guardar**. La guía estima la descarga pendiente antes de verificar los archivos. La aplicación comprueba ONNX Runtime, verifica los archivos y descarga los que faltan o están dañados. Solo guarda el perfil si la preparación termina correctamente. El micrófono sigue apagado. Para omitir el asistente, pulsa **Ir al panel**.
5. En **Pantalla**, selecciona el monitor, la posición y la duración. En X11 activa la composición. En Wayland necesitas Layer Shell o la extensión de GNOME Shell 51. En **Estilo de texto**, ajusta la tipografía, los colores y el contorno. **Probar en pantalla** o **Alt+P** muestra los subtítulos reales sin usar el micrófono.
6. Pulsa **Guardar cambios** o **Ctrl+S**. Cuando quieras capturar audio, pulsa **Iniciar micrófono**. El panel superior muestra la última frase. Los indicadores de voz y traducción muestran el progreso de las descargas, la actividad y el tiempo de la última inferencia en milisegundos.
7. **Detener micrófono** libera la fuente. **Ctrl+Q** cierra la aplicación. Si hay una bandeja compatible, cerrar la ventana la oculta y la captura sigue activa hasta detenerla o salir. Si el panel deja de responder, vuelve a abrir la aplicación desde el menú.

![Guía de configuración](setup.png)

Si cambias de traductor, usa **Modelos → Preparar modelos** con el micrófono apagado. Puedes reutilizar los modelos verificados sin conexión. **Solo original** únicamente necesita los archivos de voz.

El icono usa StatusNotifierItem sobre D-Bus en X11 y Wayland. Sin un panel compatible se mantienen los controles en la ventana. Con la ventana activa, pulsa **Ctrl+1** para Voz, **Ctrl+2** para Pantalla, **Ctrl+3** para Estilo de texto y **Ctrl+4** para Modelos.

## Idioma de la interfaz

Elige **Auto**, **EN** o **ES** en la barra lateral. La ventana y la bandeja cambian de idioma sin reiniciar la captura. La detección del idioma hablado sigue siendo automática. Si un ajuste es inválido, corrígelo antes de cambiar el idioma para conservar el borrador.

**Guardar cambios** o **Ctrl+S** conserva el idioma en el perfil como `language = "system"`, `"en"` o `"es"`. Los perfiles antiguos usan **Auto**. Se toma la primera variable con contenido entre `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` y `LANG`. Si la lista incluye varios idiomas, se usa el primer español o inglés de la lista. En los demás casos se usa inglés. Los diálogos del sistema y los errores de bibliotecas externas pueden seguir en otro idioma.

## Aceleración de voz

Al pulsar **Iniciar micrófono** se abre la entrada de audio mientras se preparan el reconocimiento y los dos sentidos de la traducción. La cola admite dos segmentos de voz mientras cargan los modelos. La primera traducción puede tardar unos segundos. La aplicación intenta usar [Fluid GGUF y parakeet.cpp](MODELS.md#optional-vulkan-speech) con Vulkan. Si faltan o falla la GPU, usa CPU. Mantén preparados los modelos ONNX para el respaldo. El indicador **Voz** muestra el motor activo. La aceleración solo afecta a la voz.

La aplicación inicia un proceso local de Rust para aislar el controlador gráfico. Si falla, vuelve a procesar la misma frase con ONNX en CPU y sigue en CPU durante esa sesión. El primer cambio puede tardar unos segundos. Detén y reinicia la captura para volver a probar Vulkan. La opción antigua `speech_device` se ignora y desaparece al guardar.

Al pulsar **Detener micrófono**, la aplicación cierra la captura y conserva los motores en memoria durante 20 segundos para acelerar el reinicio. La siguiente sesión empieza sin subtítulos pendientes y con un detector de voz nuevo. Si cambias de modelo o carpeta, se vuelven a cargar los motores afectados. Al cerrar con **Ctrl+Q** se liberan los recursos.

## Palabras cortas

La aplicación reconoce saludos y respuestas completas, como «¡Hola!», «¿Me escuchan?», «Can you hear me?» o «I can’t hear you», mediante un diccionario local. Si hay una coincidencia, el indicador muestra **Diccionario**. Se compara la frase completa y se conservan los acentos. Por ejemplo, «Sí» y «Si» se tratan de forma distinta. «No» puede quedar sin traducir. Como «De nada» y «Por favor» también existen en portugués, solo se traducen si un avance de la misma frase ya identificó español. En **Solo traducción** los avances están desactivados y estas dos expresiones se conservan en su idioma original. Si se oye una palabra equivocada, cambia a **Ambos idiomas** para revisar qué transcribió Fluid. El diccionario actúa sobre esa transcripción.

## Configuración y recarga

El perfil se guarda en `$XDG_CONFIG_HOME/subtitle-overlay/config.toml`, normalmente `~/.config/subtitle-overlay/config.toml`. **Guardar cambios** valida el formulario y reemplaza el archivo de forma atómica. **Revertir** vuelve a leer el perfil guardado. La aplicación escribe todos los ajustes y descarta los comentarios del archivo. Usa `--config RUTA` para elegir otro perfil al iniciar.

Los cambios válidos del formulario se aplican tras 240 ms sin escribir. El panel de muestra refleja el modo, los colores y la familia tipográfica con un tamaño adaptado al panel. Pulsa **Guardar cambios** para conservarlos al salir. Hasta entonces **Revertir** recupera el último perfil guardado. Si no hay archivo, recupera los valores iniciales.

La ventana comprueba el archivo cada 240 ms. Un cambio externo válido reemplaza los valores del formulario, incluidos cambios locales sin guardar. Si falla el análisis del TOML, se conserva la última configuración válida y aparece un aviso. Mientras el archivo tenga cambios que la aplicación no haya aceptado, se bloquea el guardado para evitar sobrescribirlos. Corrige el archivo y pulsa **Revertir** para volver a cargarlo. Los cambios de presentación, modo, duración, avances y traductor conservan la captura y la sesión de Fluid. Al cambiar el traductor se recargan sus dos direcciones. Una frase en curso puede quedarse con el original mientras se carga. Cambiar el micrófono o la carpeta de modelos reinicia la sesión de voz y puede interrumpir una frase. Editar el archivo con el micrófono apagado no inicia la captura.

Consulta el [ejemplo de TOML](../examples/live-captions/config.example.toml). Los colores se escriben como `#RRGGBB`. Los tiempos están en milisegundos. `partial_ms` controla el intervalo mínimo entre avances de voz. Para reducir el trabajo de CPU desactiva **Avances en vivo**. En **Solo traducción** se omiten los avances y se espera la frase completa. El original aparece si falta la traducción o si el idioma no se traduce. La preferencia de avances se conserva al volver a otro modo. `ttl_ms` controla cuánto permanece el texto en pantalla. Las traducciones tardías no prolongan ese plazo.

La captura y las traducciones se procesan localmente. La aplicación no persiste las conversaciones. Un programa de captura de pantalla puede incluir tanto la ventana como los subtítulos.
