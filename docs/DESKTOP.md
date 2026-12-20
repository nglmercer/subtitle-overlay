# Subtítulos en vivo para Linux

[Descargar](https://github.com/nglmercer/subtitle-overlay/releases/latest) · [Instalación detallada](INSTALL.md) · [Compatibilidad](BACKENDS.md#compatibility-matrix) · [Ejemplo de configuración](../examples/live-captions/config.example.toml)

La aplicación reconoce voz en el equipo. Si detecta español, traduce al inglés. Si detecta inglés, traduce al español. Para los demás idiomas conserva la transcripción. La capa de texto deja pasar los clics y mantiene el foco en la aplicación que estás usando.

![La frase inglesa Can you hear me aparece como ¿Me escuchas? en Solo traducción](desktop.png)

## Instalar y probar sin micrófono

Descarga el archivo `subtitle-overlay-x86_64-unknown-linux-gnu.tar.gz` y `SHA256SUMS` en la misma carpeta. El paquete para Linux x86-64 requiere glibc 2.43 o posterior. Si tu equipo usa otra versión, consulta [cómo compilar desde el código](INSTALL.md#build-from-source).

```sh
sha256sum --check --ignore-missing SHA256SUMS
mkdir -p "$HOME/.local/opt/subtitle-overlay-0.3.0"
tar -xzf subtitle-overlay-x86_64-unknown-linux-gnu.tar.gz \
  -C "$HOME/.local/opt/subtitle-overlay-0.3.0" --strip-components=1
cd "$HOME/.local/opt/subtitle-overlay-0.3.0"
./bin/timed "Subtítulos de prueba"
```

Si ves el texto durante tres segundos, el renderizador funciona. En X11 debes activar la composición. Wayland necesita Layer Shell o la [extensión de GNOME Shell 51](../integrations/gnome-shell/README.md).

La aplicación gráfica necesita GTK4 y libpulse. **Preparar y guardar** instala [ONNX Runtime](MODELS.md#runtime-and-storage) automáticamente en Linux x86-64 con glibc. Para capturar audio usa PulseAudio o la compatibilidad con PulseAudio de PipeWire. Desde la carpeta que acabas de abrir, crea el acceso del menú e inicia la aplicación.

```sh
./bin/live-captions install
./bin/live-captions gui
```

El acceso apunta a la ubicación actual del ejecutable. Si lo mueves, vuelve a ejecutar `install`.

## Primera sesión

![Configuración inicial con el micrófono apagado y la descarga estimada para Tiny](setup.png)

1. Elige **ES** en la barra lateral. Pulsa **Elegir entrada** para seleccionar la fuente de audio, el modo y el traductor. Empieza con **Tiny**. Para cambiar la carpeta, abre **Modelos → Examinar…**.
2. Vuelve a **Guía** con **F1**. **Preparar y guardar** instala ONNX Runtime, verifica los archivos y descarga los que falten o estén dañados. Con Tiny, una instalación nueva descarga unos 1,36 GB. Solo guarda el perfil si termina bien. El micrófono sigue apagado.
3. En **Pantalla**, elige monitor, posición y duración. En **Estilo de texto**, ajusta tipografía, colores, contorno y líneas. Pulsa **Alt+P** para probar el resultado encima de tus aplicaciones.
4. Pulsa **Ctrl+S** y después **Iniciar captura**. Deja una pausa entre frases. Los indicadores de voz y traducción muestran por separado el motor, el progreso o el tiempo empleado.
5. **Detener captura** libera la fuente de audio. Con una bandeja compatible, cerrar la ventana la oculta y la captura puede seguir activa. **Ctrl+Q** cierra la aplicación por completo.

| Pantalla y posición | Estilo de texto |
| --- | --- |
| [![Elegir el monitor y la duración](display.png)](display.png) | [![Elegir fuente, colores y contorno](style.png)](style.png) |

## Capturar una aplicación

1. Reproduce audio en la aplicación que quieres subtitular.
2. En **Elegir entrada**, selecciona **Audio del sistema o app** o **Micrófono + sistema o app**.
3. Pulsa **Actualizar aplicaciones**. En **Salida o aplicación**, elige la aplicación por nombre. Si tiene varios flujos, elige el que corresponda al audio que quieres escuchar.
4. Pulsa **Iniciar captura**. Si la aplicación se reinicia o crea otro flujo, actualiza la lista y vuelve a seleccionarla.

El selector usa la información de PipeWire, el ejecutable y los procesos padre para localizar el nombre y el icono de la aplicación en el escritorio. Si hay varios flujos con el mismo nombre, muestra también su identificador.

La selección por aplicación requiere PipeWire con `pw-dump` y `pw-record`. Para volver a capturar toda la salida, elige **Audio del sistema predeterminado**.

## Estilo por hablante

En **Hablantes** (Ctrl+5) aparecen el micrófono y el audio remoto. La lista crece con las voces detectadas, los nombres registrados y tus perfiles personalizados. Desactiva **Mostrar prefijos de hablante** para ocultar todos los nombres sin perder los estilos.

- **Nuevo perfil** ofrece el siguiente número libre y los destinos sin personalizar. **Editar** permite reasignar el destino, mostrar u ocultar el nombre, cambiar el tamaño y la posición y elegir colores distintos para el original y la traducción.
- El icono de copia clona el estilo en otro destino. La papelera elimina la personalización y recupera los valores heredados. Conserva el registro de voz.
- Usa **Alt+P** desde el editor para ver el resultado con la captura detenida. Regresa a **Perfiles** para seguir editando o pulsa **Ctrl+S** para guardar todos los cambios.

| Edición de un perfil | Registro y reconocimiento |
| --- | --- |
| [![Vista previa bilingüe y destino de Ana](speaker-editor.png)](speaker-editor.png) | [![Ajustes de reconocimiento y registro de voz](recognition.png)](recognition.png) |

## Reconocimiento de voz

1. Elige el sistema o una aplicación en **Voz**. En **Reconocimiento** (Ctrl+6) elige **Una voz** para un presentador, **Conversación** para dos voces o **Grupo** para ocho. Baja el umbral si una persona recibe varios números. Súbelo si se confunden dos personas.
2. Pulsa **F1 → Preparar y guardar** para instalar el modelo. Los números siguen el orden de detección de la sesión.
3. Para reconocer a alguien en sesiones futuras, detén la captura y vuelve a **Reconocimiento**. Con su permiso, escribe un nombre nuevo, selecciona la fuente y pulsa **Grabar 5 s y guardar ajustes** mientras habla esa persona sola. Se guardan el vector local y los ajustes actuales. En **Hablantes** puedes personalizar su perfil. Consulta [cómo borrar una referencia](MODELS.md#enrollment).

## Reducción de ruido

En **Voz**, RNNoise viene activado. Si prefieres un modelo ONNX ligero, selecciona **FastEnhancer Nano** (145 KB). Para probar con ruido o eco, elige **FastEnhancer Large** (2,09 MB). Detén el micrófono y pulsa **Preparar y guardar** en la guía para descargar solo el modelo elegido. Si el micrófono ya filtra el ruido, puedes desactivar esta opción.

El filtro ayuda a detectar cuándo hablas. El reconocimiento recibe el audio original. Silero necesita dos bloques consecutivos de 32 ms con voz para iniciar un subtítulo.

## Elegir qué aparece en pantalla

| Modo | Qué verás |
| --- | --- |
| **Ambos idiomas** | La transcripción y, cuando esté lista, la traducción en otro color |
| **Solo original** | La transcripción sin cargar los modelos de traducción |
| **Solo traducción** | La traducción de cada frase completa. Si el idioma es incierto, es otro idioma o el traductor falla, puede mostrarse el original |

**Solo traducción** espera a que termines la frase y desactiva los avances. Al cambiar de modo recuperas tu preferencia anterior. En **Pantalla**, deja desmarcada **Duración automática** para usar un tiempo fijo (5 segundos por defecto). Con duración fija, una traducción tardía conserva el tiempo restante.

Activa **Duración automática** para calcular el tiempo a 15 caracteres por segundo. Puedes ajustar la mínima y la máxima entre 300 y 60000 ms. Con los límites iniciales de 2 y 8 segundos, un saludo corto dura 2 segundos y una frase de 60 caracteres dura 4. En modo bilingüe cuenta el texto más largo desde que aparece el original. En **Solo traducción** la cuenta empieza al aparecer el texto.

## Palabras cortas

El diccionario compara frases completas y distingue «Sí» de «Si». Cuando reconoce «¿Me escuchan?» o «Can you hear me?», el indicador muestra **Diccionario**. «No» puede quedar sin traducir. «De nada» y «Por favor» también existen en portugués y requieren una señal previa de español en la misma frase. En **Solo traducción** no hay avances que aporten esa señal.

Si una traducción cambia el sentido, usa **Ambos idiomas** para ver qué entendió Fluid. El diccionario recibe el texto que produjo el reconocimiento. En las [pruebas de voz corta](PERFORMANCE.md#short-speech-and-language-routing) se observaron errores, incluso una negación añadida por el reconocedor.

## Aceleración de voz

La captura empieza mientras se cargan la voz y los dos sentidos de traducción. Una cola admite dos segmentos de audio. El primer subtítulo puede tardar unos segundos. La aplicación intenta usar la [instalación local de Fluid con Vulkan](MODELS.md#optional-vulkan-speech). Si falta o falla, procesa la voz con ONNX en CPU. La traducción y la detección de actividad de voz usan CPU.

Si el proceso de Vulkan falla, la aplicación vuelve a procesar esa frase en CPU. Para reintentar Vulkan, detén y reinicia la captura. La opción antigua `speech_device` se ignora y desaparece al guardar.

Al detener la captura, los modelos compatibles permanecen en memoria durante 20 segundos para acelerar el reinicio. Cada sesión recibe una cola nueva, sin subtítulos pendientes. Para cambiar de tamaño de traductor, selecciona el nuevo modelo y usa **Modelos → Preparar modelos** con el micrófono apagado.

## Configuración y recarga

El perfil predeterminado es `~/.config/subtitle-overlay/config.toml`. Si definiste `XDG_CONFIG_HOME`, se usa esa carpeta en lugar de `~/.config`. Puedes abrir otro perfil con `live-captions gui --config RUTA`.

| Acción | Resultado |
| --- | --- |
| Cambiar una opción válida | Se aplica después de 240 ms sin editar |
| **Guardar cambios** | Valida los valores y reemplaza el TOML de forma atómica. Se pierden los comentarios |
| **Revertir** | Recupera el perfil guardado o los valores iniciales si no existe |
| Editar el archivo desde otra aplicación | Se comprueba cada 240 ms. Un cambio válido sustituye incluso los cambios locales sin guardar |
| Guardar un TOML inválido fuera de la aplicación | Se mantiene la última configuración válida. Corrige el archivo y pulsa **Revertir** antes de guardar |

La presentación, el idioma de la interfaz, la duración, los avances y el modo cambian sin detener la captura. Cambiar de traductor recarga sus dos sentidos. Cambiar el micrófono, la reducción de ruido o la carpeta de modelos reinicia la sesión de voz y puede interrumpir una frase. Editar el perfil con el micrófono apagado no lo activa.

Los colores se escriben como `#RRGGBB`. `partial_ms` controla el intervalo mínimo entre avances y `ttl_ms` la duración fija. Con `dynamic_duration = true` se aplican `min_duration_ms` y `max_duration_ms`. Reducir los avances disminuye el trabajo de CPU. Consulta el [perfil de ejemplo](../examples/live-captions/config.example.toml).

## Idioma y atajos

**Auto**, **EN** y **ES** cambian las etiquetas y el menú de la bandeja. La detección del idioma hablado es independiente. Guarda con **Ctrl+S** para conservar `language = "system"`, `"en"` o `"es"`. En automático se consulta la primera variable con contenido entre `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` y `LANG`. Se usa el primer idioma compatible de la lista o inglés si ninguno coincide. Los diálogos del sistema pueden usar otro idioma.

| Teclas con la ventana activa | Acción |
| --- | --- |
| **F1** | Abrir la guía |
| **Ctrl+1** a **Ctrl+4** | Voz, Pantalla, Estilo de texto y Modelos |
| **Alt+P** | Probar en pantalla |
| **Ctrl+5** y **Ctrl+6** | Hablantes y Reconocimiento |
| **Ctrl+S** | Guardar |
| **Ctrl+Q** | Salir y detener la captura |

La bandeja usa StatusNotifierItem sobre D-Bus. Si tu panel no lo admite, usa los controles de la ventana. La aplicación no guarda conversaciones. Las capturas y las transmisiones de pantalla pueden incluir los subtítulos.
