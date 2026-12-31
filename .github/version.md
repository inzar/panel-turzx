## Español

Panel y vídeos para la pantalla USB TURZX / Turing de 8,8". Software libre (GPL-3.0-or-later), sin garantía.

**Novedades:**

- **Pase de fotos:** *Añadir vídeo o fotos…* admite varias fotos a la vez (JPG, PNG, WebP o BMP). Se ven enteras, con la hora y
  los datos encima, y cambian solas cada 3 a 60 segundos.
- **Ventana propia para el pase:** enseña cómo queda cada foto antes de crearlo, y deja apoyarlas en un lado de la pantalla.
- **Editar un pase ya hecho**, si las fotos siguen en el PC.

Los pases necesitan ffmpeg, como los vídeos. Aún no admiten GIF ni fotos HEIC.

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

- **Photo slideshow:** *Add video or photos…* takes several photos at once (JPG, PNG, WebP or BMP). They are shown whole, with the
  time and stats on top, and change by themselves every 3 to 60 seconds.
- **A window of its own for the slideshow:** it shows how each photo looks before creating it, and lets you rest them on one side.
- **Edit an existing slideshow**, if the photos are still on the PC.

Slideshows need ffmpeg, like videos. GIF and HEIC photos are not supported in them yet.

GPU stats are for AMD only. CPU stats other than usage need LibreHardwareMonitor and have been tested with a Ryzen.

**Which screen it is for:** only the 8.8" one (1920x480). It has been tested with a single unit, `chs_88inch.dev1_rom1.90`. We do not have any other models, so we cannot test them: other sizes are not supported, and an 8.8" screen with a different firmware version might fail.

**How to use it, without building anything (64-bit Windows 11):**

1. Download `panel-turzx-windows-x64.zip` and unzip it.
2. Close the screen's original software.
3. Open `panel-turzx.exe`. An icon appears next to the clock; everything is controlled from there.

Windows may warn that it does not recognise the program, because it is not signed. Open it with *More info → Run anyway*.

Adding videos requires ffmpeg. In a Terminal window: `winget install Gyan.FFmpeg.Essentials`

Código fuente / Source code: https://github.com/inzar/panel-turzx
