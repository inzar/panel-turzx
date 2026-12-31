## Español

Panel y vídeos para la pantalla USB TURZX / Turing de 8,8". Software libre (GPL-3.0-or-later), sin garantía.

**Novedades:**

- **Ventana de ajustes** con todas las opciones y una vista previa: la pantalla no cambia hasta pulsar *Aplicar*. Se abre
  con un clic en el icono; con el botón derecho sale un menú corto.
- **Arreglado:** al suspender el PC, la pantalla se quedaba colgada y había que desenchufarla. Ahora se apaga con el PC y
  vuelve sola, en unos 20 segundos.
- Si la pantalla deja de responder, el programa avisa.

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

- **Settings window** with every option and a preview: the screen does not change until you press *Apply*. Click the icon
  to open it; right-click for a short menu.
- **Fixed:** the screen hung when the PC went to sleep and had to be unplugged. It now turns off with the PC and comes
  back on its own, in about 20 seconds.
- The program warns you if the screen stops responding.

GPU stats are for AMD only. CPU stats other than usage need LibreHardwareMonitor and have been tested with a Ryzen.

**Which screen it is for:** only the 8.8" one (1920x480). It has been tested with a single unit, `chs_88inch.dev1_rom1.90`. We do not have any other models, so we cannot test them: other sizes are not supported, and an 8.8" screen with a different firmware version might fail.

**How to use it, without building anything (64-bit Windows 11):**

1. Download `panel-turzx-windows-x64.zip` and unzip it.
2. Close the screen's original software.
3. Open `panel-turzx.exe`. An icon appears next to the clock; everything is controlled from there.

Windows may warn that it does not recognise the program, because it is not signed. Open it with *More info → Run anyway*.

Adding videos requires ffmpeg. In a Terminal window: `winget install Gyan.FFmpeg.Essentials`

Código fuente / Source code: https://github.com/inzar/panel-turzx
