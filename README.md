# Panel para la TURZX de 8,8"

**Español** | [English](README.en.md)

**Software libre** para Windows que sustituye al programa original de la pantalla USB TURZX / Turing Smart Screen
de 8,8" (1920x480). Muestra la hora, lo que suena y el estado del PC, y reproduce vídeos de fondo con esa
información encima.

![Panel horizontal](capturas/panel.png)

## Para qué pantalla es

**Solo para la TURZX / Turing de 8,8" por USB (1920x480).** Está hecho y probado con una única pantalla, la que se
identifica como `chs_88inch.dev1_rom1.90`.

**No tenemos otros modelos**, así que no podemos probarlos ni saber si funcionan. Los de otros tamaños (3,5", 5",
2,1"...) no están soportados, y una de 8,8" con otra versión interna podría fallar. Si pruebas alguna, cuenta en
[Issues](https://github.com/inzar/panel-turzx/issues) qué modelo es y qué ha pasado.

## Qué hace

- **Panel:** hora y fecha, canción con carátula, y los datos del PC que elijas: uso, temperatura, frecuencia y consumo
  de CPU y GPU, memoria, discos, internet, volumen y el tiempo que hace. En horizontal o en vertical.
- **Vídeos de fondo:** los convierte, los sube a la pantalla (o a su tarjeta SD) y los reproduce en bucle.
- **Editor:** eliges qué franja del vídeo se ve, y mueves, estiras u ocultas la hora, los datos y la música.
- **Temas del programa original:** abre los archivos `.turtheme` de 8,8" que ya tengas, con datos reales. De momento,
  fondo, vídeo, textos, barras, círculos, agujas y gráficas. Junta el tema, su vídeo y sus letras en un solo archivo.
- **Ventana de ajustes:** todas las opciones, con una vista previa antes de aplicarlas. Se abre desde el icono junto al reloj.
- Escribe títulos en japonés, coreano y chino con las fuentes que ya trae Windows.

![Editor de vídeo](capturas/editor.png)

## Qué necesita para funcionar

| | Para qué | ¿Obligatorio? |
|---|---|---|
| Windows 11 | En Windows 10 no se ha probado | Sí |
| Pantalla TURZX de 8,8" por USB | **Solo probado con `chs_88inch.dev1_rom1.90`**; otros modelos pueden no funcionar | Sí |
| [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio | Compilar el programa tú mismo | No, si lo descargas |
| [ffmpeg](https://ffmpeg.org): `winget install Gyan.FFmpeg.Essentials` | Añadir vídeos | Solo para vídeos |
| [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) | Temperatura, frecuencia y consumo de la CPU (Ryzen). Abierto como administrador y con su servidor web en el puerto 8085 | No |
| Gráfica AMD con su controlador | Los datos de la GPU. Las NVIDIA e Intel se leen con LibreHardwareMonitor, **sin probar**: no tenemos ninguna | No |
| [RivaTuner Statistics Server](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/) | Los FPS de juegos con Vulkan u OpenGL; los de DirectX no lo necesitan | No |
| Microsoft Edge | Ver páginas web | No |
| Tarjeta microSD en la pantalla | Guardar más vídeos: sin ella caben unos 68 MB | No |

Si falta algo opcional, el resto funciona igual y ese dato se ve como "—".

### FPS de los juegos

Panel TURZX cuenta él solo las imágenes que Windows apunta de cada juego. **Ya no hace falta RivaTuner** ni ningún otro programa, y
no se mete dentro del juego. Sirve para los juegos con DirectX, y se cuentan los de la ventana que está delante.

Probado con Cuphead, Helldivers 2 y Battlefield 6 en un solo PC. Los dos últimos llevan antitrampas y funcionaron en pruebas cortas,
pero no podemos garantizar que ninguno ponga pegas.

**Si los FPS salen como «—» con un juego delante,** puede faltar un permiso de Windows. Abre Terminal como administrador, escribe esto y
después cierra la sesión de Windows y vuelve a entrar:

```
Add-LocalGroupMember -SID S-1-5-32-559 -Member $env:USERNAME
```

Los juegos con Vulkan u OpenGL pueden no salir. Para esos se puede abrir [RivaTuner](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/); mientras está abierto, los FPS son los
suyos. Ciérralo antes de jugar en línea con antitrampas, y nunca con un juego abierto: el juego puede cerrarse.

## Instalar

1. Descarga `panel-turzx-windows-x64.zip` de la [última versión](https://github.com/inzar/panel-turzx/releases/latest) y descomprímelo.
2. Cierra el programa original: solo uno puede usar la pantalla.
3. Abre `panel-turzx.exe`. Aparece un icono junto al reloj.

Windows puede avisar de que no conoce el programa, porque no va firmado: *Más información → Ejecutar de todas formas*.
Para que se abra al iniciar sesión, pon un acceso directo en la carpeta que abre `Win+R` → `shell:startup`.

**Aviso sobre los antivirus:** Kaspersky podía borrar el programa. El 31 de diciembre de 2026 nos confirmó que era una detección falsa
de la v0.8.0 y que la corregirá. Si todavía te lo borra, actualiza el antivirus. Aún no hemos avisado a otros antivirus: si el tuyo lo
marca, cuéntanoslo en Issues. El código es público y el archivo se compila en GitHub. Si no te convence, no lo instales, o compílalo tú.

### Compilarlo tú

```
git clone https://github.com/inzar/panel-turzx
cd panel-turzx
cargo build --release
```

Queda en `target\release\panel-turzx.exe`.

## Usar

Pulsa el icono junto al reloj para abrir los ajustes. Arriba se ve cómo quedaría; en la pantalla no cambia hasta pulsar
**Aplicar**. Con el botón derecho sale un menú corto para cambiar de vídeo, clonar una ventana o salir.
Al volver a abrirse, el programa sigue con lo último que se veía.

- **Qué se ve:** el panel, un vídeo o un tema. Ahí se añaden, se editan sus recuadros y se borran, uno o todos.
- **Pase de fotos:** al añadir, elige varias a la vez (JPG, PNG, WebP, BMP, HEIC del iPhone o GIF, que se mueven). Van por orden de nombre, de 3 a 60 segundos cada una, y se
  ven enteras, centradas o apoyadas en el lado que quieras. *Editar* cambia un pase ya hecho si las fotos siguen en el PC. En su
  ventana se ordenan arrastrando las miniaturas, y se añaden o quitan. Se guardan en la pantalla como un vídeo, así que también necesita ffmpeg.
- **Ubicación:** dice dónde está guardado lo elegido y abre su carpeta. Los temas están en el PC; los vídeos y los pases, en la
  pantalla, donde Windows no puede entrar, así que abre la del archivo original.
- **Sobre el vídeo:** si se ve la hora, los datos y la música.
- **Datos del PC:** cuáles se ven, en el panel y sobre los vídeos.
- **Disco:** de cuál es la temperatura, y el que enseñan los temas que no dicen la letra.
- **Página web:** se abre en una ventana aparte de Edge, sin tus cuentas ni extensiones, y se copia en la pantalla aunque otra la
  tape. No la minimices; se cierra al elegir otra cosa.
- **Clonar ventana** (menú del icono): copia una ventana abierta hasta que se cierre. Si otra la tapa del todo, los navegadores dejan de
  moverse, y si se minimiza se queda la última imagen.
  La página web y la ventana clonada son para mirar progresos, avisos o notificaciones, **no para ver vídeos**: se copian a menos de
  20 imágenes por segundo y un vídeo se ve a saltos. Para vídeos, añádelos en los ajustes: así se ven fluidos.
- **Brillo:** cuánto brilla, y a qué horas se apaga sola.
- **Postura:** horizontal, vertical y las dos al revés. Un vídeo se pone del revés al momento, con el mismo archivo; para
  pasarlo de horizontal a vertical hace falta otro, porque se ve otra parte de la imagen.

En el editor, los recuadros se alinean solos; con Mayús se mueven libres. También sirve para el panel, que guarda una colocación para cada postura. **Restablecer recuadros** los devuelve a su sitio.

Los ajustes se guardan en `%LOCALAPPDATA%\panel-turzx`, y los temas en su carpeta `temas`. Esos `.turtheme` ya lo llevan todo
dentro: se pueden copiar a otro PC y añadirlos allí sin más archivos.

El programa sale en español si Windows está en español, y en inglés en los demás casos. Para forzar uno, pon la
variable de entorno `PANEL_TURZX_IDIOMA` en `es` o `en`.

## Límites conocidos

- Mientras sube un vídeo, la pantalla se queda quieta. Se puede cancelar; tarda hasta unos 15 segundos en soltarse.
- Los FPS de juegos con Vulkan u OpenGL pueden salir como «—» sin RivaTuner. El ventilador de la CPU y la bomba de agua necesitan activar la placa
  base en LibreHardwareMonitor (*File → Hardware → Motherboard*), y la temperatura del disco, que sea NVMe.
- De los temas aún no se ven algunas animaciones; al añadir uno se avisa de lo que
  falta. Los temas y sus letras no vienen con el programa: son de sus autores.
- El tiempo que hace viene de [open-meteo.com](https://open-meteo.com) (datos CC BY 4.0). Solo se le consulta si escribes una
  ciudad en los ajustes y tienes su recuadro a la vista, y solo se le manda la ciudad. Se escribe «ciudad, región, país»; la
  región y el país solo hacen falta si hay varias con el mismo nombre: «Córdoba, España».
- Las fotos HEIC necesitan dos extensiones de Microsoft Store: *Extensiones de imagen HEIF* y *Extensiones de vídeo HEVC*.
- Los vídeos se reproducen sin sonido.
- `espejo.exe`, que copia una ventana en la pantalla, es experimental.

## Pruebas

`cargo test`. Las que usan la pantalla o ffmpeg van aparte, con el panel cerrado:
`cargo test --release --lib -- --ignored --test-threads=1`

## Créditos

El protocolo de la pantalla está tomado de
[turing-smart-screen-python](https://github.com/mathoudebine/turing-smart-screen-python) (GPL-3.0-or-later).
Para entender los vídeos y la tarjeta SD se consultaron también
[turing-smart-screen-cli](https://github.com/phstudy/turing-smart-screen-cli),
[go-turing-smart-screen](https://github.com/aleksclark/go-turing-smart-screen),
[turing-smart-screen (C#)](https://github.com/usausa/turing-smart-screen),
[turing-system-monitor-rs](https://github.com/Dexyonise/turing-system-monitor-rs),
[glimmer](https://github.com/Osiriz/glimmer), [lcdmuse](https://github.com/Phenix704/lcdmuse),
[trx-screen](https://github.com/Vaeli0s/trx-screen), [luzeira](https://github.com/eriik-rz/luzeira),
[libre-panel](https://github.com/syntensa/libre-panel), [MiraLite](https://github.com/julian-schulte/MiraLite) y
[turing-screen](https://github.com/alexwbaule/turing-screen).

Proyecto no oficial, sin relación con el fabricante. Hecho con ayuda de Claude Code.

## Licencia: software libre

Puedes usar este programa para lo que quieras, estudiarlo, modificarlo y compartirlo, con o sin cambios.
Si distribuyes una versión, tiene que seguir siendo libre: con la misma licencia y con su código fuente.

Se publica bajo la [Licencia Pública General de GNU, versión 3 o posterior](LICENSE) (GPL-3.0-or-later),
sin garantía de ningún tipo.
