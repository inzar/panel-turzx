## Español

Panel y vídeos para la pantalla USB TURZX / Turing de 8,8". Software libre (GPL-3.0-or-later), sin garantía.

**Aviso sobre Kaspersky:** puede marcar el programa como sospechoso y borrarlo. Creemos que es una falsa alarma y lo vamos a
comunicar a Kaspersky. El código es público y el archivo se compila en GitHub. Si no te convence, no lo instales, o compílalo tú.

**Novedades:**

- **Pase de fotos más completo:** ordenar arrastrando las miniaturas, quitar y añadir fotos, GIF que se mueven y fotos HEIC del
  iPhone.
- **El tiempo que hace:** tiene su propio recuadro, con un dibujo animado, la mínima y la máxima y, si quieres, mañana. Escribe en los ajustes ciudad, región, país. Viene de open-meteo.com; solo se
  le manda la ciudad.
- **Más datos del PC:** voltajes, vueltas de los ventiladores, bomba de agua, RAM en GB y temperatura del disco.
- **Temas del programa original más fieles:** gráficas, agujas, el tiempo, y barras a trozos, con degradado y con contorno.
- **Cancelar también la subida** de un vídeo, no solo la conversión.
- **Botón «Ubicación…»:** dice dónde está guardado cada tema, vídeo o pase.

Los pases necesitan ffmpeg, como los vídeos. Las HEIC necesitan además las extensiones HEIF y HEVC de Microsoft Store.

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

**Note about Kaspersky:** it may flag the program as suspicious and delete it. We believe this is a false alarm and will report it
to Kaspersky. The code is public and the file is built on GitHub. If you are not convinced, do not install it, or build it yourself.

**What is new:**

- **A more complete photo slideshow:** reorder by dragging the thumbnails, remove and add photos, moving GIFs and iPhone HEIC
  photos.
- **The weather:** it has its own box, with an animated drawing, the low and high and, if you like, tomorrow. Type city, region, country in the settings. It comes from open-meteo.com; only the city
  is sent.
- **More PC stats:** voltages, fan speeds, water pump, RAM in GB and disk temperature.
- **Themes from the original program look closer to it:** charts, hands, the weather, and segmented, gradient and outlined bars.
- **Uploads can be cancelled too**, not just conversions.
- **“Location…” button:** tells you where each theme, video or slideshow is stored.

Slideshows need ffmpeg, like videos. HEIC photos also need the HEIF and HEVC extensions from the Microsoft Store.

GPU stats are for AMD only. CPU stats other than usage need LibreHardwareMonitor and have been tested with a Ryzen.

**Which screen it is for:** only the 8.8" one (1920x480). It has been tested with a single unit, `chs_88inch.dev1_rom1.90`. We do not have any other models, so we cannot test them: other sizes are not supported, and an 8.8" screen with a different firmware version might fail.

**How to use it, without building anything (64-bit Windows 11):**

1. Download `panel-turzx-windows-x64.zip` and unzip it.
2. Close the screen's original software.
3. Open `panel-turzx.exe`. An icon appears next to the clock; everything is controlled from there.

Windows may warn that it does not recognise the program, because it is not signed. Open it with *More info → Run anyway*.

Adding videos requires ffmpeg. In a Terminal window: `winget install Gyan.FFmpeg.Essentials`

Código fuente / Source code: https://github.com/inzar/panel-turzx
