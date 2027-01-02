# UltraStarT

*Creador de canciones para UltraStar*

[English](README.md) · **Español**

> **Programa independiente y no oficial**, compatible con el formato de canciones de UltraStar. No
> pertenece al proyecto UltraStar ni a UltraStar Deluxe ni a UltraStar WorldParty, ni a sus autores, ni está respaldado por
> ellos (más en [Avisos](#avisos)).

**UltraStarT** convierte cualquier canción en un archivo de karaoke **UltraStar** (`.txt`). Saca
las notas, el ritmo y la letra por ti, y luego te deja corregirlo todo en un editor de notas
cómodo. Está pensado para quien nunca ha hecho una canción de UltraStar: empieza con un botón,
revisa lo que ha encontrado y guarda.

Aunque su objetivo es crear y editar canciones, **también es un juego de karaoke en sí mismo**:
hasta 6 jugadores, cada uno con su micrófono y su color, cantan a la vez y compiten por la
puntuación. Con el botón **🎮 Modo Juego** de la pantalla de inicio eliges canciones y jugadores y
a cantar, sin pasar por el editor. Y con **🎓 Entrenar la voz** puedes conocer tu voz y practicar con
ejercicios.

> **Sobre la IA:** ayuda muchísimo en el trabajo de creación (aislar la voz, sacar las notas, el
> ritmo y la letra), pero **está muy lejos de ser infalible**. Prueba siempre la canción cantándola
> y ajústala antes de subirla a cualquier plataforma online para compartir canciones.

![El editor de notas con la canción de ejemplo](docs/es/editor.png)

## Primeros pasos

1. **Descárgalo** de [Releases](#descargas) y ábrelo: no hay que instalar nada.
2. **Prepara el programa.** La primera vez te ofrece los programas gratuitos que le ayudan (ffmpeg, las IAs y
   yt-dlp), cada uno con su botón. Puedes seguir sin ellos e instalarlos cuando quieras.
3. **Haz el recorrido guiado**, que enseña cada zona, o sáltatelo: se repite desde **Ayuda**.
4. **Crea una canción:** elige **«✨ Todo automático»** en la pantalla de inicio y abre un audio, un vídeo o un
   enlace de YouTube. ¿Solo quieres curiosear? Pulsa **«Probar con el ejemplo»**.
5. **Repasa** lo que ha encontrado (tecla **J**), guarda y **cántala** en el **🎮 Modo Juego**.

El manual (F1) lo explica con calma en *Tu primera canción, paso a paso*.

## Capturas

*Hechas con el programa recién instalado y sus opciones de fábrica, sin personalizar nada.*

| | |
|:---:|:---:|
| ![Preparar el programa](docs/es/setup.png) | ![Recorrido guiado](docs/es/tour.png) |
| **La primera vez:** qué programas gratuitos conviene instalar | **Recorrido guiado:** qué es cada cosa, y pruébalo al momento |
| ![Pantalla de inicio](docs/es/home.png) | ![Manual con buscador](docs/es/manual.png) |
| **Inicio:** crear una canción o ir a cantar | **Manual de uso** con buscador, tu primera canción paso a paso y trucos para principiantes |
| ![Modo Juego: canciones para elegir](docs/es/game.png) | ![Modo kiosko](docs/es/kiosk.png) |
| **Modo Juego:** canciones, jugadores y dificultad | **Modo kiosko:** rejilla de carátulas, vista previa y ficha de cada canción |
| ![Cantando: un jugador](docs/es/sing.png) | ![Cantando: dos jugadores, una fila cada uno](docs/es/sing2.png) |
| **Cantando:** las notas se encienden al acertar y la letra se colorea | **Con dos jugadores:** una fila y una puntuación para cada uno |
| ![Aspecto de la pantalla de canto](docs/es/look.png) | ![Separar instrumentos](docs/es/stems.png) |
| **Aspecto de la pantalla:** todo lo que puedes cambiar después | **Separar instrumentos:** voz, batería, bajo, guitarra… en archivos aparte |
| ![Entrenar la voz: la prueba](docs/es/voice.png) | ![Entrenar la voz: un ejercicio](docs/es/train.png) |
| **Entrenar la voz:** hasta dónde llegas, aire, firmeza y afinación | **Ejercicios** con puntuación, nota a nota |

*Las canciones de las capturas son inventadas y sus portadas están generadas para el ejemplo; la del editor y
la que se canta es «Asturias, patria querida», tradicional, con una voz sintética. En «Separar instrumentos» la
IA ya está instalada, y los resultados de «Entrenar la voz» son de muestra.*

### Cómo viene de fábrica

| | Al abrirlo por primera vez | Dónde se cambia |
|---|---|---|
| Idioma | El de tu sistema en Linux; español en Windows y macOS | Preferencias (`Ctrl+,`) |
| Tamaño de la interfaz | Automático, según tu pantalla | Preferencias |
| Tema | Neón | Preferencias |
| Modo | Avanzado (todas las herramientas) | *Sencillo / Avanzado*, en la barra de arriba |
| Al abrir un audio | «✋ Nada, lo hago yo» | Pantalla de inicio |
| IAs | Ninguna instalada; se usan los métodos integrados | Ayuda → *Preparar el programa* |
| Descargas de YouTube | Vídeo H.264 hasta 1080p en MP4 y audio MP3 | *Formatos*, en la pantalla de inicio |
| Juego | Un jugador, dificultad Normal, desde el principio de la canción | Modo Juego |
| Pantalla de canto | Una fila por jugador, letra al 125 % (170 % en el kiosko) | Modo Juego → *Aspecto de la pantalla* |

Para volver a dejarlo así: **Archivo → 👤 Exportar o importar el perfil…** → restaurar las opciones predeterminadas.

## Qué hace

### Del audio a la canción
- **Modo automático con un clic:** aísla la voz, quita los coros, saca las notas y el ritmo,
  reconoce la letra y la coloca en las notas. Antes de empezar te enseña un resumen de «Qué va a
  usar» (cada cosa con su botón «cambiar») y al terminar solo tienes que revisar lo marcado.
- **Modo Sencillo y Avanzado:** el sencillo enseña solo lo imprescindible; el avanzado, todos los ajustes.
- **Aislar la voz:** método rápido integrado o IA de alta calidad, a elegir entre **Demucs**
  (equilibrado, mejor calidad o alternativo) y **RoFormer** (la voz más limpia, con menos restos de
  instrumentos). Puedes escuchar solo la voz y guardarla.
- **Coros y voces de fondo:** separa la voz principal de las armonías, con un método integrado o
  con un modelo de IA de karaoke, para que no metan notas falsas. Los coros se pueden escuchar,
  guardar y mezclar aparte.
- **Detección del tono:** integrada (rápida) o con IA: **CREPE** (tiny o full) o **RMVPE**
  (entrenada con canto, aguanta bien los restos de música).
- **Ritmo:** detección de pulsos, BPM y GAP automáticos, resolución ajustable (hasta fusas), tempo
  fijo o «tocar el ritmo». Al volver a analizar una canción que ya tiene notas puedes **mantener su
  BPM y su GAP**.
- **Reconocimiento de la letra** con **Whisper** o **WhisperX** (momento exacto de cada palabra),
  letra sincronizada descargada de **LRCLIB**, o marca tú las sílabas al ritmo. **«Ajustar las
  palabras a la voz»** mueve las frases que el reconocimiento dejó fuera de sitio hasta donde de
  verdad se canta (y se puede deshacer).
- **Reemplazar el audio** de un proyecto por otra versión: si es la misma grabación encuentra solo
  cuánto se ha desplazado y mueve las notas, el GAP y la letra. Si es **otra versión** (un cover, la
  original, otra velocidad o tonalidad), **«🎤 Encajar las notas con la voz»** escucha lo que se canta y
  busca el GAP, el BPM y la transposición con los que tus notas casan.
- **Partir de un MIDI** o de un `.txt` de UltraStar ya hecho.
- **Duetos** a partir de dos pistas de voz separadas.
- **Transcribir audio a texto:** saca la letra de cualquier audio sin crear un proyecto.

### Editor
- Rollo de piano con forma de onda, rejilla de pulsos, zoom y selección múltiple (arrastrar o Ctrl+clic).
  Con **Mayús al arrastrar**, las notas se mueven en línea recta (solo en el tiempo o solo de tono),
  con una línea guía.
- **🔎 Revisión rápida** (teclas J, H, U): salta de un sitio sospechoso al siguiente, lo arregla o lo da
  por bueno.
- **🎯 Revisión final** frase a frase: ¿casa la voz con los tonos? Cada frase dice si encaja, se escucha
  con la voz o en A/B, se recalcula su tono y, si se canta antes o después, **«↔ Mover la frase»** la
  lleva a su sitio.
- **Deshacer y rehacer** de verdad para cualquier cambio (notas, letra, BPM, GAP, datos de la canción).
- **Paneles laterales plegables** (F7 el izquierdo, F8 el derecho, o la flecha de su borde) para
  dejarle más sitio al mapa; la próxima vez se abren como los dejaste.
- El mapa puede **seguir la reproducción** por páginas o de forma continua, o quedarse quieto.
- **Comparar nota y audio:** gráfico del tono de la voz sobre las notas, comprobación de tonos que
  marca las notas dudosas para revisarlas una a una (y recuerda las ya revisadas), y tolerancia
  ajustable.
- Muchas ayudas para elegir el tono correcto: mezclador para comparar la canción con el tono de las
  notas, sonidos de voz humana y varios instrumentos, tono de referencia, cambio de octava, la voz
  aislada sola, repetir una frase y **velocidad de reproducción** más lenta o más rápida.
- **Metrónomo** que suena al ritmo real de la canción aunque el BPM del archivo esté multiplicado.
- Herramientas para arreglar lo que sacó el modo automático: ajustar las notas a la voz, limpieza
  de notas falsas, pincel borrador, unir vibratos, revisión frase a frase, palabras de Whisper,
  mover una frase de octava, partir y unir notas, desplazar la letra.
- **Canta con el micrófono** (eligiendo cuál) para comprobar que las notas coinciden, con
  **puntuación de prueba**.
- **Vista previa de karaoke a pantalla completa**, con el vídeo y su retraso ajustable. La sílaba
  que se canta **crece y vuelve a su tamaño** durante la nota (también en los melismas); se puede
  apagar.
- Las canciones largas (30 minutos o más) empiezan a sonar al momento: se preparan por trozos
  mientras suenan, sin cortes ni desfases. Las de menos de 5 minutos se preparan enteras.
- **⊟ Mapa en dos vistas** (arriba y abajo), cada una con su sitio y su zoom, para ver a la vez un
  estribillo y su repetición; con 📌 una vista se queda quieta. Al pulsar una línea de la caja de
  letra, el mapa salta a esa frase.
- **🔁 Clonar un bloque:** copia un estribillo ya ajustado (notas, tonos, letra y finales de frase)
  en los demás sitios donde se repite; busca solo los sitios con la misma letra y se puede deshacer.
- **Pegar donde quieras:** haz clic en un hueco del mapa (aunque esté lejos o en la otra vista) y
  Ctrl+V pone las notas justo ahí. Al seleccionar con un recuadro, el mapa se mueve solo si llegas
  al borde.
- **Letra a medias:** las líneas de la caja que aún no casan con sus notas se quedan marcadas y
  guardadas para terminarlas luego. **✂‿ Separar y juntar sinalefas** parte la letra en sílabas y
  une con «_» las palabras que se cantan en una sola nota.
- **👻 Instrumentos fantasma:** pinta en el mapa el tono del bajo, la guitarra, el piano… con una
  línea tenue, para ver si parte de la voz se fue a un instrumento.

### Modo Juego (karaoke)
- **Elige las canciones** de tu biblioteca, de la carpeta de canciones de UltraStar que tengas en el
  equipo (las encuentra solo) o de cualquier carpeta, o añade `.txt` sueltos. Funciona con listas
  de miles de canciones, con buscador, «3 al azar», mezclar y reordenar.
- **Al azar, pero con criterios:** solo en español, solo en inglés, de los 80, de 1995 a 2005, de un
  género, duetos, favoritas, sin cantar todavía… Valen para «3 al azar», «Sorpréndeme» y la fiesta.
- **Una sola o una lista entera:** haz clic en una canción y canta solo esa, o pon varias en la lista
  con «+» y cántalas seguidas.
- **Escucha 30 segundos** de cada canción antes de elegirla: suena su `#PREVIEWSTART`, su medley
  (normalmente el estribillo) o, si no tiene, un trozo pasado el primer tercio.
- **De 1 a 6 jugadores**, cada uno con su nombre, su micrófono y su color, todo junto bajo el número
  de jugadores (a los nuevos se les pone un micrófono libre). En los duetos cada uno elige qué
  cantante hace. Los que quitas se recuerdan y vuelven con un clic.
- **Notas compartidas o una fila por jugador**, como en UltraStar: en los duetos cada jugador ve las
  notas de su cantante.
- **Cinco dificultades:** Fácil, Normal y Difícil deciden cuánto fallo se perdona (cuanto más cerca
  de la nota cantes, más puntos), y da igual la octava. Hasta 10000 puntos por canción, las doradas
  valen el doble y las de rap puntúan por el ritmo.
  - **Estricto:** como Difícil, pero además en la misma octava que la voz de la canción. El programa la
    averigua escuchándola, aunque el `.txt` esté escrito en otra, y avisa en pantalla si tienes que
    subir o bajar una octava.
  - **Sandbox:** da igual el tono y solo cuenta cantar a tiempo; ideal para peques (no guarda récords
    ni medallas).
- **Empezar desde el principio o justo antes de cantar** (se salta la introducción y deja unos
  segundos para prepararte), y el pitido de las notas como guía, si lo quieres.
- **⚡ Canciones cortas:** solo el estribillo de cada canción (su medley o unos 40 segundos), para
  rondas rápidas.
- **🔥 Duelo:** dos jugadores cara a cara, cada uno en su fila, con un marcador en directo que se
  inclina hacia el que va ganando.
- **🎵 Solo escuchar:** la lista suena entera con su letra y su vídeo, sin micrófonos ni puntos.
- **🎤 Pasa el micro:** un solo micrófono para varios, una frase cada uno; la pantalla avisa a quién
  le toca.
- **🎓 Modo ensayo:** la canción va más despacio sin cambiar el tono, R repite la frase en bucle y
  se ve qué nota dar.
- **🙈 Letra a ciegas:** algunas frases se cantan de memoria, con puntos extra si las aciertas.
- **⏭ Seguir sin parar:** la siguiente canción de la lista empieza sola.
- **🏅 Medallas** para cada jugador (primera canción, rachas, notas doradas, puntuaciones altas,
  maratón…), que se guardan de una vez para otra.
- **Pensado para la tele del salón:** la letra y las puntuaciones crecen según el tamaño de la
  pantalla, las puntuaciones van en recuadros que se leen bien (con su tamaño ajustable) y, si la
  ventana no cabe en la pantalla, se ajusta sola.
- **Aviso antes de la letra:** tras una pausa, una cuenta atrás 3-2-1 avisa de que vuelve a cantarse.
- **Efectos:** chispas donde la voz da en la nota, destellos al clavar una nota (rayos en las doradas) y
  una valoración al acabar cada frase («¡Perfecto!», «¡Genial!»…) con la racha 🔥 de notas seguidas.
- **Volumen** del juego y **ajustes de cada micrófono:** ganancia, sensibilidad y una prueba con
  medidor de nivel y la nota que oye.
- Al terminar cada canción, **puntuaciones y total acumulado**, con «Siguiente», «Repetir» o volver a
  elegir (también con Esc).
- **Aspecto de la pantalla a tu gusto:** cuánto oscurecer el vídeo, notas más o menos
  transparentes, tamaño (hasta el 250 %) y posición de la letra, sombra, contorno o banda oscura
  detrás, color de lo cantado y efectos de la letra (crece, rebota, brilla, frases que aparecen, la
  línea que se canta va llegando, mayúsculas), notas apagadas que se encienden al cantarlas y
  tamaño de las puntuaciones. El modo kiosko tiene su propio tamaño de letra. Vale también para la
  vista previa del editor.
- **Modo kiosko** a pantalla completa: las canciones en una rejilla con sus carátulas; al pararte en
  una suena su trozo y se ve su vídeo, con una ficha (año, idioma, duración, BPM, notas, registro,
  velocidad, veces cantada y récord…). Se maneja con el teclado, el ratón o **un mando** (Xbox,
  PlayStation o genérico) y todas las opciones están en sus menús:
  - **Ordenar y agrupar** por artista, título, año (por décadas), género, idioma, edición, las más
    cantadas, las cantadas hace poco o las **últimas añadidas**.
  - **Filtrar la cuadrícula:** solo las de uno o varios idiomas, de unos años, de un género, los
    duetos, las que tienen vídeo, las favoritas (★), las que aún no se han cantado o las recientes.
  - **🔲 Cuadrícula a tu gusto:** cuántas portadas por fila (también con − y + o Ctrl + rueda), la
    separación, qué se ve en ellas y el panel de la canción normal, estrecho u oculto.
  - **Se adapta a la pantalla:** en una TV con la escala de Windows alta todo se ajusta solo para caber
    (y se cambia con Ctrl + y Ctrl −).
  - **Cola de peticiones:** cada uno escribe su nombre al añadir su canción y la pantalla avisa
    «¡Le toca a Marta!».
  - Menús con mucho contraste que se manejan enteros con el mando, también **los nombres y los
    micrófonos** de los jugadores.
  - **▶ Cantar ya** o **🎵 Solo escuchar** una canción suelta sin meterla en la lista.
  - **Volumen** siempre a mano, que cambia al momento también la muestra que está sonando, y salir
    con Esc (pregunta antes).
  - **🎲 Sorpréndeme:** elige una canción al azar con una ruleta de carátulas.
  - **🏆 Récords:** las canciones más cantadas y la mejor puntuación de cada una (quién, cuándo y en
    qué dificultad).
  - **🎈 Modo fiesta:** de 2 a 4 equipos y varias rondas (canciones al azar o las de la lista); cada
    equipo se lleva la media de sus jugadores y gana el que gane más rondas. Con «por turnos» canta
    un jugador de cada equipo en cada ronda, para muchos jugadores y pocos micrófonos.
  - **Salvapantallas:** si nadie toca nada, va enseñando canciones a pantalla completa con su
    portada, su vídeo y su música.

### Entrenar la voz (Herramientas → 🎓 Entrenar la voz)
- **Prueba de voz** en cuatro pasos: qué notas alcanzas, tu tipo de voz aproximado, cuánto aguantas el
  aire, y lo firme y afinado que cantas.
- **Ejercicios con puntuación** adaptados a tu voz: control del aire, nota larga, cinco notas,
  arpegio, escala, saltos, agilidad y repetir de oído; sueltos o en una sesión de unos 5 minutos.
- **Canciones para tu voz:** tu biblioteca ordenada por lo bien que te va cada una.
- **Afinador y piano**, tu **progreso** por jugador y **consejos** para cuidar la voz.

### Comprobaciones antes de guardar
- Encuentra notas solapadas, sílabas vacías, frases demasiado rápidas para cantarlas, espacios mal
  puestos, pausas dentro de una frase, demasiadas notas doradas… y arregla casi todo solo.
- **Corrector ortográfico** con los diccionarios libres de LibreOffice (se descargan si hacen falta).
- **Medida de dificultad** (sílabas por segundo, rango, saltos grandes).

### Proyectos y biblioteca
- Cada canción es una carpeta de proyecto con el audio, el vídeo, la portada y el `.txt` juntos.
- **Descarga de YouTube** con yt-dlp (vídeo y audio por separado, con cookies del navegador y PO
  Token si YouTube lo pide), convertidos con **ffmpeg** (audio MP3/AAC/Opus, vídeo
  H.264/HEVC/VP9/AV1, MP4/MKV/WebM).
- **Proyectos recientes** en la pantalla de inicio y una **biblioteca** con buscador, orden (artista,
  título, últimas añadidas…) y filtros (género, idioma, año, edición, archivos que faltan…), cambio de datos
  en grupo, revisión y arreglo de muchas canciones a la vez, borrado a la papelera y **cancionero
  en PDF** para imprimir.
- Lee `.txt` antiguos con cualquier codificación (UTF-8, UTF-16, Windows-1252, tildes rotas) y guarda en UTF-8.
- **Copia la canción terminada directamente a la carpeta de canciones de UltraStar.**
- Arrastra y suelta audio, vídeo, `.txt` o MIDI sobre la ventana.

### Separar instrumentos (Herramientas → 🎸 Separar instrumentos)
- Saca de cualquier canción, con IA y en tu ordenador, **la voz, la batería, el bajo y el resto**
  (y también **guitarra y piano** con el modelo de 6 pistas), o la voz y el acompañamiento con
  **RoFormer**, cada parte en su propio archivo.
- Opciones avanzadas: modelo (Demucs normal, afinado, 6 pistas, MDX o RoFormer), separar también la
  **voz principal de los coros**, crear una **mezcla «sin batería», «sin voz»…**, formato **WAV
  (16, 24 o 32 bits), FLAC o MP3**, calidad, pasadas, solape, carpeta de salida y procesador
  (automático, CPU o GPU; si la GPU se queda sin memoria, sigue solo con la CPU).
- No toca el archivo original: crea una carpeta «<nombre> - Pistas» al lado.

### Gestor de canciones (Herramientas → Gestor de canciones)
- Una tabla con toda tu colección de UltraStar: qué archivos tiene cada canción, idioma, edición,
  género, año, una **nota de calidad de 0 a 100** según las comprobaciones de la app, el **formato
  del audio y del vídeo** (códec, tamaño de imagen y kbps) y lo que tiene mal.
- **Unas 30 tareas en lote** (UTF-8, ordenar etiquetas, rellenar con las etiquetas ID3 del audio,
  renombrar a «Artista - Título», arreglar GAP y BPM, medley, saltos de línea…); **grupos de tareas
  guardados**; cada lote guarda copias y **se puede deshacer**, con un registro que se abre en el
  editor de texto.
- Cambia un dato (idioma, edición…) en muchas canciones a la vez, o desde el menú del botón derecho.
- Encuentra **canciones repetidas**, audio más corto que las notas y audio de poca calidad.
- **Extensiones en minúsculas** (`.MP3`, `.JPG`, `.AVI` → `.mp3`, `.jpg`, `.avi`) dentro y fuera del
  `.txt`, para que las canciones funcionen igual en Windows, Linux, macOS y Android.
- **Portada sugerida**: si una canción no tiene portada y en su carpeta hay una imagen que puede
  serlo, la propone y la pone con un clic (o en lote).
- **Listas de reproducción** (`.upl`), pestaña **📊 Cifras** (por idioma, género y década) y
  **exportar a Excel (CSV)**.

### Comodidad
- Interfaz en **español, inglés, portugués, francés, alemán e italiano**.
- **⬇ Preparar el programa:** la primera vez te propone instalar ffmpeg (para el Modo Juego), las IAs
  locales (para el editor) y yt-dlp (para descargar), cada cosa con un botón. Está siempre en el menú
  **Ayuda**.
- Menús ordenados por lo que haces: **Archivo** (empezar, abrir, guardar, esta canción, perfil),
  **Editar** (con submenús *Notas y voz*, *Limpiar y corregir notas*, *Frases y notas doradas* y
  *Dueto*; lo que no se puede usar sin canción sale desactivado), **Herramientas**, **Ver** y
  **Ayuda**.
- **✖ Cerrar la canción** (o el ✖ junto a su nombre arriba): la quita del editor sin borrar sus
  archivos y pregunta antes si hay cambios sin guardar. Si vas al inicio, **pulsa el nombre de la
  canción** arriba para volver al editor.
- **Tu trabajo no se pierde:** también pregunta al abrir otra canción, y si el programa se cierra de
  golpe, la próxima vez te ofrece **recuperar los cambios**.
- **Las herramientas se abren en ventanas aparte**, con sus secciones en una columna, que puedes sacar de la principal y hacer tan
  grandes como quieras (se puede desactivar en Preferencias). Si una ya estaba abierta y tapada, al
  volver a elegirla en el menú **pasa al frente**. En ventanas pequeñas las barras pasan
  a varias filas en lugar de cortarse, y el Modo Juego se desplaza.
- **👤 Exportar o importar el perfil** (`.ustperfil`): tus ajustes, estadísticas del Modo Juego,
  progreso de la voz, palabras del corrector, estrofas y proyectos recientes en un solo archivo, para hacer una copia o
  pasarlos a otro ordenador. Antes de importar guarda una copia del perfil que tenías. Ahí
  mismo puedes **restaurar las opciones predeterminadas**.
- Ventana de **Preferencias** (`Ctrl+,`): idioma, tema, **tamaño de la interfaz**, tamaño de la
  letra del mapa, modo Sencillo/Avanzado, seguir la reproducción, **notación** (automática, Do-Re-Mi,
  C-D-E o alemana) y más.
- **Conversor de audio y vídeo** (menú Herramientas): formatos listos o personalizados (MP4, MKV,
  WebM, MOV, MP3, OGG, Opus, FLAC…; H.264, HEVC, AV1, VP9; calidad o bitrate, resolución, 10 bits),
  por **CPU o GPU** (NVIDIA, Intel, AMD, VA-API, Apple: solo se ofrecen las que funcionan en tu
  equipo), con recorte, **igualar el volumen** y elección de pista de audio y subtítulos. Siempre
  crea una copia y nunca sobrescribe nada.
- Micrófonos (en el Modo Juego o directamente en **Herramientas → Configurar micrófonos**): cada
  jugador puede usar **un lado de una entrada estéreo**, así los dos micrófonos de
  un adaptador USB tipo SingStar valen para dos jugadores; pruébalos todos a la vez, cada uno con su
  barra de volumen. Si la entrada llega en mono (los dos lados iguales) lo avisa y explica cómo
  cambiarlo; en Windows, con un botón que abre su ajuste de grabación. También avisa si uno de los
  lados no recibe nada.
- Seis temas de color: neón (el de inicio), oscuro, claro, océano, atardecer y alto contraste.
- Manual de uso integrado (F1), con buscador: **tu primera canción paso a paso**, **trucos y consejos
  para principiantes**, un capítulo que explica **cómo funcionan UltraStar y los archivos
  `.txt`**, otro de **formas recomendadas de trabajar** (crear una
  canción, arreglar un `.txt`, cambiar el audio por otra versión…), ayuda con todos los atajos y un
  glosario **para los curiosos** que explica qué son ffmpeg, yt-dlp, la CPU y la GPU, los modelos de
  IA locales, etc.
- **Recorrido guiado** la primera vez (y siempre en **Ayuda**): señala cada zona del programa, explica
  para qué sirve y deja probar algunas allí mismo con una canción de ejemplo.
- **Cada modelo de IA explicado** donde se elige: qué hace bien, qué límites tiene y cuándo conviene.
- Avisa cuando hay una versión nueva.
- Canción de ejemplo (la tradicional «Asturias, patria querida», de dominio público) para probarlo
  todo sin tener ningún archivo propio.

## Descargas

Cada cambio se compila solo para **Linux, Windows y macOS** (pestaña *Actions*).
Las versiones publicadas (etiquetas `v…`) están en **Releases**:

| Sistema | Archivo | Cómo abrirlo |
|---|---|---|
| Linux (PC) | `UltraStarT-…-Linux-x86_64.AppImage` | Dale permiso de ejecución (`chmod +x`) y ábrelo. |
| Linux (ARM: Raspberry Pi 4/5, portátiles ARM) | `UltraStarT-…-Linux-aarch64.AppImage` | Igual que el anterior. |
| Windows (PC) | `UltraStarT-…-Windows-x64.zip` | Descomprime y abre `UltraStarT.exe`. [¿Windows avisa?](#windows-avisa-al-abrirla) |
| Windows (ARM: Snapdragon, Surface) | `UltraStarT-…-Windows-arm64.zip` | Igual que el anterior. |
| macOS | `UltraStarT-…-macOS.dmg` (Apple Silicon e Intel) | Arrastra la app a Aplicaciones. No está firmada por Apple, así que la primera vez: clic derecho → *Abrir*. |

### Windows avisa al abrirla
La primera vez puede salir una ventana azul: **«Windows protegió su PC»**. No quiere decir que se haya
encontrado un virus, sino que Windows no conoce todavía el archivo: la app es gratuita y no lleva una
firma digital de pago, y cada versión nueva empieza de cero. Les pasa a muchos programas libres pequeños.

**Para abrirla:** pulsa *Más información* y luego *Ejecutar de todas formas*.

**Para comprobar antes tu descarga:**
1. Descárgala solo de la página **Releases** de este proyecto.
2. Abre PowerShell en la carpeta de la descarga y escribe `Get-FileHash` y el nombre del `.zip`.
3. El resultado tiene que ser igual que el **SHA-256** de ese archivo en la página de la versión (da igual
   mayúsculas o minúsculas). Esa huella la calcula GitHub con los archivos que él mismo compila a partir
   del código público; si no coincide, borra el archivo y no lo abras. (Desde la versión 0.17.2.)

Si lo que avisa es un **antivirus** que dice haber encontrado una amenaza concreta, no lo fuerces:
comprueba la huella y cuéntalo en *Issues*. Si tu Windows 11 tiene activado el *Control inteligente de
aplicaciones*, puede bloquearla sin dar opción de seguir.

### Herramientas adicionales
La propia app las instala desde **Ayuda → ⬇ Preparar el programa** o **Herramientas → Herramientas de IA local y dependencias**, dentro
de su carpeta y sin permisos de administrador. Todas las IAs funcionan en tu ordenador; instala
solo las que quieras (en cada paso solo se pueden elegir las instaladas):

| Para qué | Herramienta | Tamaño aproximado |
|---|---|---|
| Separar la voz (paso 1) | **Demucs** | unos 3 GB con PyTorch |
| | **RoFormer** y separador de coros (audio-separator) | poco más; los modelos se descargan al usarlos |
| Detectar el tono (paso 2) | **CREPE** | poco más (usa el PyTorch de Demucs) |
| | **RMVPE** | unos 450 MB, sin PyTorch |
| Reconocer la letra (paso 3) | **Whisper** | usa el PyTorch de Demucs |
| | **WhisperX** | 2–3 GB, en su propia carpeta |
| Dependencias | **ffmpeg** (convertir audio y vídeo) y **yt-dlp** (YouTube) | unos 80 MB y 35 MB |

Se descargan en segundo plano y de una en una: puedes poner varias en cola y seguir trabajando, y
también dejar descargados de antemano los modelos de las IAs. Junto a cada modelo se ve cuánta
memoria necesita aproximadamente (VRAM con la GPU, RAM con el procesador) y si cabe en tu
equipo: de 1 GB los más pequeños a unos 10 GB Whisper large-v3.

No hace falta tener Python: si no lo encuentra, la app descarga **uv**, que trae su propio Python.

**GPU:** la app detecta la tuya (NVIDIA, AMD, Intel o Apple) e instala el PyTorch que le
va: CUDA para NVIDIA (Linux y Windows) y ROCm para AMD (Linux). Con ellas las IAs van mucho más
rápido. En la ventana de herramientas puedes elegir si las IAs usan la **GPU** o el
**procesador** (o dejarlo en automático).

Sin ffmpeg el editor y el Modo Juego funcionan con audio MP3, AAC (M4A), OGG, WAV y FLAC; para el
audio Opus y para ver los vídeos (vista previa y Modo Juego) hace falta ffmpeg.

En Linux el sonido sale por PipeWire, PulseAudio o ALSA (`pw-cat`, `pacat`, `aplay`) o por `ffplay`.

### Dónde guarda sus archivos
| | Ajustes | Datos (herramientas, diccionarios) |
|---|---|---|
| Linux | `~/.config/ultrastar-creador` | `~/.local/share/ultrastar-creador` |
| Windows | `%APPDATA%\ultrastar-creador` | `%LOCALAPPDATA%\ultrastar-creador` |
| macOS | `~/Library/Application Support/ultrastar-creador` | la misma |

## Problemas frecuentes
- **La ventana no se abre** (algunas máquinas virtuales o Wine): arranca con
  `ULTRASTART_RENDERER=glow` o `ULTRASTART_RENDERER=wgpu` para cambiar la forma de dibujar.
- **No se oye nada:** revisa el volumen de *Canción* en la barra de abajo o en el mezclador.
- **Todas las notas están desplazadas:** revisa el GAP, o el BPM si se van separando poco a poco.
- **El tempo sale al doble o a la mitad:** usa *Tocar el ritmo* o pon un tempo fijo y vuelve a analizar.
- **Notas una octava arriba o abajo:** selecciónalas y usa *+1 octava* / *−1 octava*.
- **YouTube no descarga:** en *Herramientas → Herramientas de IA local y dependencias* entra en *Dependencias* y pulsa *Actualizar* en yt-dlp. En esa ventana se actualizan también ffmpeg y todas las IAs.
- **Las palabras de Whisper caen fuera de sitio:** en el paso 3 pulsa *Ajustar las palabras a la voz*.
- **He cambiado el audio por otra versión y las notas no casan:** en *Reemplazar el audio* pulsa
  *Encajar las notas con la voz* y repasa con la *Revisión final*; ajusta el vídeo con *Retraso del vídeo*.
- **No veo las opciones de abajo o una ventana no cabe:** las herramientas son ventanas aparte que se
  pueden agrandar; en *Preferencias* puedes también reducir el *tamaño de la interfaz*.
- **Dos micrófonos en un adaptador y los dos jugadores oyen lo mismo:** la entrada llega en mono.
  Ponla en estéreo en el sistema (en Windows, el botón *Abrir la grabación de Windows* de la sección
  *Jugadores* lleva directo a ese ajuste).
- **En Estricto casi no saco puntos:** la canción puede estar fuera de tu registro. Si cantas la nota
  buena en otra octava, la pantalla lo avisa; elige canciones de cantantes con una voz parecida a la
  tuya o juega en *Difícil*, donde da igual la octava.
- **El metrónomo va muy rápido:** no debería: suena al ritmo real aunque el BPM esté multiplicado para tener más resolución. Si no, revisa el BPM.

## Línea de comandos y depuración

Algunas utilidades funcionan sin abrir la ventana, para scripts y pruebas (`UltraStarT --help` las lista todas; los nombres van en inglés en todos los idiomas):

```
UltraStarT --check <canción.txt o carpeta>      # problemas de cada canción (--json para scripts)
UltraStarT --analyze cancion.mp3               # notas, tempo y GAP en un .txt (nunca sobrescribe sin --force)
UltraStarT --info                              # versión, sistema, ffmpeg, yt-dlp, IAs y micrófonos
UltraStarT --log                               # abre la app guardando un registro de depuración
UltraStarT --renderer glow                     # otra forma de dibujar la ventana, si no se ve bien
```

Códigos de salida: 0 bien, 1 hay problemas graves en alguna canción, 2 error.
Dentro de la app, **Ayuda → 🐞 Informe para depurar** muestra lo mismo que `--info` con un botón para
copiarlo, activa el registro de depuración y avisa si hay un informe de un fallo anterior
(`ultimo_fallo.txt` en la carpeta de datos). Pégalo al abrir un aviso en «Issues».

## Compilar a mano

Necesitas [Rust](https://rustup.rs) (estable).

```sh
cargo build --release
```

El programa queda en `target/release/`. En Debian/Ubuntu además necesitas:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libgl1-mesa-dev libasound2-dev libgtk-3-dev pkg-config
```

Las pruebas se lanzan con `cargo test`. Los scripts para crear el AppImage y el `.dmg` de macOS
están en `packaging/`, y la compilación automática de GitHub en `.github/workflows/build.yml`.

## Colaborar

Los fallos, ideas y *pull requests* son bienvenidos en la pestaña *Issues*. Si avisas de un
problema, di tu sistema, la versión de la app (menú *Ayuda → Acerca de UltraStarT*) y, si
puedes, adjunta el `.txt`.

## Licencia

UltraStarT es software libre con licencia [MIT](LICENSE).

Usa estas bibliotecas de terceros, cada una con su licencia: egui/eframe, image, rustfft, rfd,
serde_json y cpal (MIT o Apache-2.0), y Symphonia (MPL-2.0). Las herramientas que se instalan
aparte (ffmpeg, yt-dlp, Demucs, audio-separator y los modelos RoFormer, CREPE, RMVPE, Whisper y WhisperX) y los diccionarios de LibreOffice que se descargan para
el corrector tienen sus propias licencias y no forman parte de este programa.

## Avisos

- **Proyecto independiente.** UltraStarT no está relacionado con UltraStar Deluxe, UltraStar
  WorldParty, Vocaluxe, Performous ni sus autores, ni lo respaldan. El nombre «UltraStar» solo indica con qué programas de
  karaoke son compatibles las canciones que crea. «UltraStar» y los demás nombres pertenecen a
  sus dueños.
- **Código propio.** Todo el código de UltraStarT, también el Modo Juego y el modo kiosko, está
  escrito desde cero; no incluye código, imágenes, sonidos ni temas de esos programas. Solo lee y
  escribe el formato de canciones `.txt`, que es público y usan muchos programas.
- **Derechos de las canciones.** La música, las letras, los vídeos y las portadas tienen sus propios
  derechos de autor. Úsalos solo cuando tengas permiso y respeta las condiciones de las páginas de
  donde los descargues (por ejemplo YouTube).
- **Sin garantía.** Se ofrece tal cual, sin garantías de ningún tipo, como dice la licencia MIT.
