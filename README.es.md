<div align="center">

<img src="https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/logo.png" alt="logo de tubetui" width="120">

# tubetui

**YouTube y tus propios videos y música, en la terminal.**

Una TUI rápida y pensada para el teclado, escrita en Rust: buscá, mirá,
descargá y organizá videos y música sin abrir el navegador, y bajá de la
red eD2k (P2P) con un daemon de aMule que tubetui configura por vos.

[![crates.io](https://img.shields.io/crates/v/tubetui?color=7aa2f7&logo=rust)](https://crates.io/crates/tubetui)
[![Release](https://img.shields.io/github/v/release/polblancoo/tubetui?color=9ece6a)](https://github.com/polblancoo/tubetui/releases/latest)
[![Licencia: AGPL-3.0](https://img.shields.io/badge/licencia-AGPL--3.0-bb9af7)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-e0af68?logo=rust)](https://rustup.rs)

[English](https://github.com/polblancoo/tubetui/blob/main/README.md) · **Español** ·
[Sitio web](https://polblancoo.github.io/tubetui/) ·
[Descargas](https://github.com/polblancoo/tubetui/releases/latest) ·
[Ayudar al proyecto](#ayudar-al-proyecto)

</div>

Los videos se reproducen con [mpv](https://mpv.io): en su propia ventana por
defecto (la pestaña muestra los detalles del video y qué ver a continuación), o
dibujados **dentro de la app** en [kitty](https://sw.kovidgoyal.net/kitty/).
Cada video se abre en su propia pestaña. La interfaz está en español e inglés
(`Ctrl+y l` cambia).

![Resultados de búsqueda con el panel de vista previa y la miniatura del video elegido](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/preview.png)

![Un video de YouTube reproduciéndose dentro de tubetui, en kitty](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/video.png)

![Búsqueda de canales con la foto y la descripción del canal junto a la lista](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/channels.png)

![El menú de descarga: elegí la calidad, o solo audio, antes de descargar](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/download.png)

![Ajustes: todas las opciones en grupos, con su valor actual](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/settings.png)

![Música sonando detrás de la lista: portadas, etiquetas, espectro, progreso, volumen y botones](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/music.png)

![Listas de música: se arman con las canciones marcadas y quedan como archivos .m3u](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/music-lists.png)

![La papelera: lo que borró tubetui, para devolver o borrar para siempre](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/trash.png)

![Búsqueda P2P: cada búsqueda abre su solapa de color arriba, con los archivos encontrados](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/p2p-search.png)

![Servidores P2P: usuarios, archivos y ping de cada servidor eD2k, ordenables, con la lista bajada por tubetui](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/p2p-servers.png)

![Terminadas P2P: se reproducen acá, o se marcan y se mandan a la papelera](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/p2p-done.png)
![Buscador de carpetas bajo cada caja que pide una ruta: escribí unas letras y elegí con las flechas](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/folder-search.png)
![Encuentra letras que no están juntas](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/folder-search-fuzzy.png)

> Esta es una versión resumida. La referencia completa (modo overlay, bandeja del
> sistema, tmux/zellij, configuración, proxy, Invidious…) está en el
> [README en inglés](https://github.com/polblancoo/tubetui/blob/main/README.md).

## El menú

Seis entradas; las páginas de cada una son **sub-pestañas** sobre la lista.
`↑` `↓` eligen una entrada, `←` `→` (o un clic) cambian de sub-pestaña, `Esc`
vuelve.

| Menú | Sub-pestañas |
|---|---|
| **Inicio** | Mis recomendaciones · Por lo que vi · Descubrir |
| **Canales** | Suscripciones · Mis canales · Descubrir canales |
| **Buscar** | Buscar videos · Buscar canales |
| **Biblioteca** | Ver después · Historial · Mis listas |
| **En tu equipo** | Mis videos · Mi música · Listas de música · Descargas · Papelera |
| **Descargas P2P** | Descargas · Buscar · Ajustes (hoy con aMule; otras redes más adelante) |
| **Ajustes** | Ajustes · Acerca de |

## Qué hace

**YouTube**
- **Recomendaciones** (tu feed de inicio), **Descubrir** (lo más visto de la
  semana sobre tus temas, fuera de tus canales y de tu historial),
  **Suscripciones** (lo más nuevo de tus canales, en vivo y próximos primero),
  **Mis canales** y **Descubrir canales**
- **Por lo que vi**: lo que YouTube pone en *A continuación* de tus últimos 10
  videos vistos, sin los que ya viste
- **Mis listas**: tus listas de YouTube, más *Videos que me gustan* y *Ver
  después*; `Enter` abre una, `x` la borra de YouTube (después de preguntar)
- **Historial**: todo lo que viste, con el día, en tubetui y, con sesión
  iniciada, también en YouTube
- **Retomar donde dejaste**: al cerrar un video se recuerda el segundo; al
  abrirlo sigue desde ahí y las listas muestran cuánto llevás
- **Aviso de videos nuevos**: cada 15 minutos se revisan tus suscripciones; los
  nuevos se anuncian en la barra de estado, se cuentan en el menú y, con
  `notify-send`, salen como notificación de escritorio
- **Shorts ocultos** en todas las listas (un ajuste los vuelve a mostrar)
- **Títulos en tu idioma**: YouTube muestra el título de un video en el idioma que se le pide, así que uno con título en el tuyo ya no sale en inglés. *Ajustes → Apariencia y teclado → Idioma de los títulos de YouTube* elige español o inglés (el de la app por defecto; el historial siempre va en inglés)
- **Tus canales favoritos primero**: los que más mirás se marcan con ⭐
- **Búsqueda** en todo YouTube, solo en tus canales o dentro de un canal (`Tab`
  cambia el alcance); también de canales y de listas
- **Vista previa** con **miniatura**, duración y **cuánto pesa** la descarga a
  tu calidad (*💾 Descarga ≈ 84 MB (1080p)*)
- **Detalles del video** y **A continuación** en su pestaña; al terminar, el
  primer video sin ver se reproduce en la misma pestaña (se puede apagar)
- **Mouse**: clic selecciona, doble clic abre, la rueda desplaza (sobre el
  video: volumen), clic en la barra salta; el **clic derecho** abre un menú con
  lo que se puede hacer ahí
- **Arrastrá los bordes** entre el menú, la lista y la vista previa para cambiar
  su ancho (también con `{` `}` y `<` `>`); los anchos se recuerdan
- **Suscribirse** (`s`), **me gusta / no me gusta** (`g` / `G`), **ver después**
  (`l`), **descargar** con subtítulos (`d`, o `D` para elegir la calidad: la
  mejor, 2160p…360p, solo audio), abrir el **canal** (`c`)
- **Comentarios** junto a *A continuación*; `PgUp` / `PgDn` los desplazan
- **Resumen con IA** (`S`), guardable como Markdown con el nombre del video

**Reproducción**
- Video dentro de kitty, ventana de mpv u **overlay** (X11)
- Volumen, silencio, avance, **subtítulos**, audio **original / subtitulado /
  doblado** e idioma mientras mirás (el video recarga en el mismo segundo)
- **Transmisiones en vivo** (🔴) con [streamlink](https://streamlink.github.io)
  si está instalado
- **Traducción de voz** (`T`) con [vot-cli](https://github.com/FOSWLY/vot-cli)
- **Pantalla completa** (`f`), **solo audio** (`a`), **capítulos** (`[` `]`),
  **[SponsorBlock](https://sponsor.ajay.app)** y **reproducción automática**
- Calidad (`v`) y códec (`b`) al vuelo; si un video no carga, la barra de estado
  dice por qué y `Enter` lo reintenta

**En tu equipo**
- **Mis videos** y **Mi música** listan los archivos de las carpetas que elijas.
  La música muestra sus **etiquetas** (artista, álbum, pista) y su **portada**
  (incrustada, o `cover.jpg` / `folder.jpg` en la carpeta; un archivo de video
  muestra un fotograma). Suena **detrás de la lista**, en un **reproductor**
  debajo: espectro animado, progreso (clic para saltar), volumen y botones
  anterior / pausa / siguiente / parar. Sin ffmpeg funciona, sin el espectro
- **Listas de música**: `p` agrega la canción (o las marcadas) a una lista con
  el nombre que quieras; son archivos `.m3u` comunes. `Enter` la abre, `x`
  saca una canción (o borra la lista; las canciones quedan)
- **Descargas P2P** (entrada del menú, con solapas `←` `→`): descargas de la
  red eD2k con un *daemon* de aMule (`amuled`): no hace falta la ventana de
  aMule. Instalá el daemon (un paquete de tu sistema, o aMule 3.x, que baja
  mucho más rápido) y apretá `Enter` en la sección: tubetui lo configura con
  sus propias carpetas y puertos (lo terminado va a `~/.config/tubetui/Incoming`
  y las partes a `Temp`, al lado; no toca un aMule que ya uses), lo arranca y
  se conecta solo. Sus puertos son TCP 14662 y UDP 14672; abrilos en el router (o poné
  `tcp_port` y `udp_port` en `[amule]`) o queda con ID bajo y baja lento: la solapa de
  Ajustes dice cuál tenés. Solapas:
  - **Descargas**: la cola con progreso, velocidad y fuentes, que se refresca
    sola. `Enter` pausa o reanuda, y reproduce en el reproductor de tubetui un
    video o una canción ya terminados; `n` agrega un link `ed2k://`, `x`
    cancela (pide confirmar).
  - **Terminadas**: lo que ya está en la carpeta de descargas terminadas, lo más
    nuevo primero; `Enter` reproduce un video o canción acá, o dice dónde está otro archivo;
    `x` lo manda a la papelera (espacio marca varios) y desde Papelera lo devolvés o lo borrás para siempre.
  - **Buscar**: cada búsqueda abre una solapa de color arriba (`[` `]` o un clic
    para cambiar, `x` o el menú del clic derecho para cerrarla o editarla): `/` busca archivos (`t` elige dónde: tu servidor, todos o Kad),
    `o` ordena por fuentes, tamaño, nombre o tipo, `Enter` descarga.
  - **Servidores**: los servidores eD2k con usuarios, archivos y ping, el
    conectado marcado; `Enter` se conecta a uno, `n` agrega uno (`ip:puerto`),
    `x` lo quita, `R` baja la lista otra vez, `o` ordena (usuarios, archivos, ping, nombre).
  - **Ajustes**: redes, velocidades y las carpetas de descargas y temporales
    (`Enter` las cambia).

  En *Configuración → Archivos* hay dos interruptores: arrancar el daemon solo
  cuando tubetui lo necesita, y arrancarlo al encender la compu (Linux). Si el
  daemon no está, la sección muestra qué instalar, paso a paso. Un aMule que ya
  uses con el control remoto activado se usa tal cual. Sirve con aMule 2.3 y
  3.x (la 2.3 no puede bajar sola la lista de servidores). La conexión es TCP
  sin cifrar: dejala en esta compu o en un túnel. Avanzado: `[amule]` en
  `config.toml` (`address`, `password`, `incoming_dir`, `temp_dir`)
- **Papelera**: lo que hay en la papelera del sistema. `Enter` lo
  devuelve, `x` lo borra para siempre, `E` la vacía, `espacio` marca varios.
  Por defecto lista todo lo que tiene el sistema; apagá *Papelera: mostrar todo lo
  del sistema* en los ajustes para ver solo lo que mandó tubetui.
  (Listarla requiere Linux o Windows; en macOS los archivos igual van a la papelera)
- Ordená con el teclado: `espacio` marca, `m` mueve a una carpeta (un nombre
  nuevo la crea). Donde escribas la ruta de una carpeta o archivo, las que coinciden
  salen debajo de la caja: `↑` `↓` eligen, `Tab` entra a una, `Enter` acepta. En cualquier
  caja de texto `←` `→` `Home` `End` mueven el cursor y `Delete` y `Backspace` editan en cualquier punto.
  `Ctrl+y r` recarga la lista donde estés
- **Descargas** con progreso, velocidad y tiempo restante; `x` cancela

**Cuenta y ajustes**
- Iniciá sesión con cualquier navegador instalado (Brave, Chrome, Chromium,
  Vivaldi, Edge, Opera, Firefox) o **importá un `cookies.txt`** en máquinas sin
  navegador
- Una pantalla de ajustes para todo; los cambios van a `config.toml` y
  conservan tus comentarios
- La barra de abajo siempre muestra las teclas que sirven ahora; `Ctrl+y ?` las
  lista todas
- Se puede **no guardar historial** (`keep_history = false`) y **apagar los
  íconos** (`icons = "off"`)
- Parámetros propios para mpv (`mpv_parameters`) sin tocar tu `mpv.conf`

## Terminales soportadas

Las miniaturas y el video embebido dependen del protocolo de imágenes de la
terminal; tubetui lo detecta solo.

| Terminal | Protocolo | Miniaturas | Video embebido |
|---|---|---|---|
| kitty | kitty | sí | sí |
| WezTerm, iTerm2 | imágenes iTerm2 | sí | no (ventana de mpv) |
| foot, mlterm, contour, xterm `-ti vt340` | Sixel | sí | no (ventana de mpv) |
| alacritty y otras | ninguno | no | no (ventana de mpv) |

Para forzar un protocolo: `TUBETUI_GRAPHICS=kitty|iterm2|sixel|none`.

## Requisitos

- [`mpv`](https://mpv.io) y [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) en el `PATH`
- Para video embebido: la terminal [kitty](https://sw.kovidgoyal.net/kitty/)
- Opcionales: [`streamlink`](https://streamlink.github.io) (en vivo),
  [`vot-cli`](https://github.com/FOSWLY/vot-cli) (traducción de voz), `ffmpeg` (espectro de la música, portadas y
  fotogramas de archivos locales), `wmctrl` (pantalla completa en X11)

tubetui lo comprueba solo: si falta algo, abre un **chequeo del sistema** con lo
que hay, lo que no y el comando para instalarlo con tu gestor de paquetes. También
está en Ajustes → *Revisar el sistema*.

## Instalación

Hay paquetes listos para cada versión en el
[sitio web](https://polblancoo.github.io/tubetui/#descargas) y en
[GitHub Releases](https://github.com/polblancoo/tubetui/releases/latest):

- **Windows**: `tubetui-x86_64-windows-setup.exe` (instala para tu usuario, agrega
  tubetui al PATH y puede instalar mpv y yt-dlp con winget), o el `.zip` portable
- **Debian / Ubuntu / Mint**: `sudo apt install ./tubetui_amd64.deb`
- **Otros Linux**: `tubetui-x86_64-linux.tar.gz`
- **macOS (Apple Silicon)**: `tubetui-aarch64-macos.tar.gz`

O desde el código en Linux / macOS con el instalador, que primero revisa el
compilador de C, Rust (1.88 o más nuevo), mpv y yt-dlp:

```sh
curl -sSf https://raw.githubusercontent.com/polblancoo/tubetui/main/install.sh | sh
```

o a mano, donde corra Rust 1.88+:

```sh
cargo install tubetui
```

> Si dice `feature edition2024 is required`, tu Rust es viejo (las versiones de
> las distros suelen serlo). Instalá uno actual con [rustup](https://rustup.rs).

## Teclas

Los comandos globales llevan el **prefijo `Ctrl+y`** (como tmux): apretá
`Ctrl+y`, soltá, y después:

| Tecla | Acción |
|---|---|
| `b` | mostrar / ocultar el menú |
| `m` | ir al menú |
| `f` | pantalla completa |
| `n` `p` `0-9` | pestaña siguiente / anterior / por número (`0` = Inicio) |
| `x` | cerrar la pestaña |
| `/` | buscar en YouTube |
| `l` | español / inglés |
| `?` | todos los atajos, explicados |
| `q` | salir |

En las listas: `↑↓` / `jk`, `←→` sub-pestañas, `Enter`, `Esc` vuelve, `Tab`
menú ↔ lista, `l` ver después, `w` guardar en Ver después de YouTube, `s`
suscribirse, `g` / `G` me gusta / no me gusta, `d` descargar (`D` elige la
calidad), `c` canal, `a` solo audio.

Mirando: `espacio` pausa, `←→` avanzar, `↑↓` volumen, `m` silencio, `j`
subtítulos, `i` original / subtítulos / doblado, `v` calidad, `b` códec, `f`
pantalla completa, `[` `]` capítulos, `a` audio ⇄ video, `PgUp` `PgDn`
comentarios.

## Configuración

tubetui guarda su configuración en `config.toml` (en `~/.config/tubetui/` en
Linux). Casi todo se cambia desde **Ajustes**; el archivo conserva tus
comentarios. Todas las opciones están documentadas en el
[README en inglés](https://github.com/polblancoo/tubetui/blob/main/README.md#configuration).

## Ayudar al proyecto

Si tubetui te sirve, la página **Acerca de** lista direcciones para donar (están
en [`donate.toml`](donate.toml)).

Otras formas de ayudar, todas gratis: **[dale una estrella al repositorio](https://github.com/polblancoo/tubetui)**,
contáselo a un amigo, [abrí un issue](https://github.com/polblancoo/tubetui/issues)
con un error o una idea, o mandá un pull request.

### Versiones

La misma lista está en la página **Acerca de**. Las notas completas de cada una
están en la [página de releases](https://github.com/polblancoo/tubetui/releases).

| Versión | Qué trajo |
|---|---|
| 0.16 | El idioma de los títulos de YouTube se elige en Ajustes (por defecto el de la app): un video con título en tu idioma lo muestra, no el inglés; las fechas y los conteos se leen en español |
| 0.15 | Buscador de carpetas bajo cada caja que pide una ruta; el cursor se mueve y se edita en cualquier lugar de la caja; los archivos locales se ordenan por fecha de descarga; las búsquedas P2P ya no terminan vacías; los videos solo para miembros no se listan |
| 0.14 | Descargas P2P (eD2k): tubetui configura y arranca un daemon de aMule, sin su ventana, con solapas de descargas, búsqueda, servidores y ajustes, y reproduce lo terminado; la papelera con todo lo del sistema; la pestaña de la canción abre Mi música |
| 0.13 | cola, orden, capítulos, clips, grupos, resumen con IA, menú de calidad al descargar, parámetros de mpv, motivo de fallo y reintento, paneles que se arrastran con el mouse, reproductor de música con portadas, espectro y listas, papelera |
| 0.12 | buscar en el historial, fotos de canales, columnas ajustables |
| 0.11 | miniaturas en cualquier terminal, Ver más tarde de YouTube |
| 0.10 | búsqueda general, páginas de canal, actualizar desde la app |

## Aviso

tubetui usa la API interna no oficial de YouTube y la sesión de tu navegador.
Eso puede ir contra los Términos de Servicio de YouTube: usalo bajo tu propio
riesgo. Las cookies dan acceso a tu cuenta: nunca las compartas.

## Licencia

[AGPL-3.0-only](LICENSE).
