## Español

Panel y vídeos para la pantalla USB TURZX / Turing de 8,8". Software libre (GPL-3.0-or-later), sin garantía.

**Novedades:**

- **Temas del programa original:** *Añadir tema…* abre los `.turtheme` de 8,8" que ya tengas, con su vídeo de fondo, textos,
  barras, círculos y los datos de tu PC. Junta el tema, su vídeo y sus letras en un solo archivo.
- **Datos nuevos en los temas:** memoria en MB, voltajes, modelos de CPU y gráfica, ventiladores y temperatura del disco.
- Al abrirse, el programa sigue con lo último que se veía.

Este programa no incluye temas ni letras: son de sus autores. Aún no se ven las agujas ni las gráficas, ni los FPS y el tiempo
que hace. El ventilador de la CPU necesita activar la placa base en LibreHardwareMonitor (*File → Hardware → Motherboard*).

Los datos de la gráfica son solo para AMD. Los de la CPU, salvo el uso, necesitan LibreHardwareMonitor y se han probado con un Ryzen.

**Para qué pantalla es:** solo la de 8,8" (1920x480). Está probado con una única pantalla, `chs_88inch.dev1_rom1.90`. No tenemos otros modelos, así que no podemos probarlos: los de otros tamaños no están soportados, y una de 8,8" con otra versión interna podría fallar.

**Cómo usarlo, sin compilar nada (Windows 11 de 64 bits):**

1. Descarga `panel-turzx-windows-x64.zip` y descomprímelo.
2. Cierra el programa original de la pantalla.
3. Abre `panel-turzx.exe`. Aparece un icono junto al reloj; todo se maneja desde ahí.

Windows puede avisar de que no conoce el programa, porque no va firmado. Se abre con *Más información → Ejecutar de todas formas*.

Para añadir vídeos hace falta ffmpeg. En una ventana de Terminal: `winget install Gyan.FFmpeg.Essentials`

## English

Panel and videos for the 8.8" TURZX / Turing USB screen. Free software (GPL-3.0-or-later), with no warranty.

**What is new:**

- **Themes from the original program:** *Add theme…* opens the 8.8" `.turtheme` files you already have, with their background
  video, texts, bars, circles and your PC stats. It puts the theme, its video and its fonts in a single file.
- **New stats in themes:** memory in MB, voltages, CPU and GPU models, fans and disk temperature.
- When it opens, the program goes back to what was last shown.

No themes or fonts are included: they belong to their authors. Hands, line charts, FPS and the weather are not shown yet. The CPU
fan needs the motherboard enabled in LibreHardwareMonitor (*File → Hardware → Motherboard*).

GPU stats are for AMD only. CPU stats other than usage need LibreHardwareMonitor and have been tested with a Ryzen.

**Which screen it is for:** only the 8.8" one (1920x480). It has been tested with a single unit, `chs_88inch.dev1_rom1.90`. We do not have any other models, so we cannot test them: other sizes are not supported, and an 8.8" screen with a different firmware version might fail.

**How to use it, without building anything (64-bit Windows 11):**

1. Download `panel-turzx-windows-x64.zip` and unzip it.
2. Close the screen's original software.
3. Open `panel-turzx.exe`. An icon appears next to the clock; everything is controlled from there.

Windows may warn that it does not recognise the program, because it is not signed. Open it with *More info → Run anyway*.

Adding videos requires ffmpeg. In a Terminal window: `winget install Gyan.FFmpeg.Essentials`

Código fuente / Source code: https://github.com/inzar/panel-turzx
