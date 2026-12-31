## Español

Panel y vídeos para la pantalla USB TURZX / Turing de 8,8". Software libre (GPL-3.0-or-later), sin garantía.

**Aviso sobre los antivirus:** Kaspersky podía borrar el programa. El 31 de diciembre de 2026 nos confirmó que era una detección falsa
de la v0.8.0 y que la corregirá. Si todavía te lo borra, actualiza el antivirus. Aún no hemos avisado a otros antivirus: si el tuyo lo
marca, cuéntanoslo en Issues. El código es público y el archivo se compila en GitHub. Si no te convence, no lo instales, o compílalo tú.

**Novedades:**

- **Panel a tu gusto:** los recuadros del panel se mueven, se estiran y se quitan, como los de los vídeos. **Restablecer recuadros** los
  devuelve a su sitio.
- **Página web en la pantalla:** escribe la dirección en los ajustes. Necesita Microsoft Edge.
- **Clonar ventana:** en el menú del icono, copia en la pantalla una ventana abierta.
  La página web y la ventana clonada son para mirar progresos, avisos o notificaciones, **no para ver vídeos**: se copian a menos de
  20 imágenes por segundo y un vídeo se ve a saltos. Para vídeos, añádelos en los ajustes: así se ven fluidos.
- **FPS del juego,** en el panel y en los temas. Necesita RivaTuner Statistics Server abierto.
- **Elegir el disco** que enseñan los temas y del que sale la temperatura.
- **Gráficas NVIDIA e Intel,** con LibreHardwareMonitor. **Sin probar:** no tenemos ninguna. Si tienes una, cuéntanos cómo va.
- **Vistas previas animadas** en los ajustes y en el editor.

**Para ver los FPS hace falta RivaTuner (nuevo):** es un programa gratuito aparte, y tiene que estar abierto mientras juegas. Sin él todo
lo demás funciona igual y los FPS salen como «—». Se instala desde [Guru3D](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/), su
página oficial, o en una ventana de Terminal: `winget install Guru3D.RTSS`. Probado con RivaTuner 7.3.7 y Cuphead.

**Ciérralo antes de jugar en línea con antitrampas** (Helldivers 2, por ejemplo): puede chocar con él e impedir que el juego arranque.

Los pases necesitan ffmpeg, como los vídeos. Las HEIC necesitan además las extensiones HEIF y HEVC de Microsoft Store.

Los datos de la gráfica se han probado con una AMD. Los de la CPU, salvo el uso, necesitan LibreHardwareMonitor y se han probado con un Ryzen.

**Para qué pantalla es:** solo la de 8,8" (1920x480). Está probado con una única pantalla, `chs_88inch.dev1_rom1.90`. No tenemos otros modelos, así que no podemos probarlos: los de otros tamaños no están soportados, y una de 8,8" con otra versión interna podría fallar.

**Cómo usarlo, sin compilar nada (Windows 11 de 64 bits):**

1. Descarga `panel-turzx-windows-x64.zip` y descomprímelo.
2. Cierra el programa original de la pantalla.
3. Abre `panel-turzx.exe`. Aparece un icono junto al reloj; todo se maneja desde ahí.

Windows puede avisar de que no conoce el programa, porque no va firmado. Se abre con *Más información → Ejecutar de todas formas*.

Para añadir vídeos hace falta ffmpeg. En una ventana de Terminal: `winget install Gyan.FFmpeg.Essentials`

## English

Panel and videos for the 8.8" TURZX / Turing USB screen. Free software (GPL-3.0-or-later), with no warranty.

**Note about antivirus programs:** Kaspersky could delete the program. On December 31, 2026 it confirmed to us that this was a false
detection of v0.8.0 and that it will be fixed. If it still deletes it, update your antivirus. We have not contacted other antivirus
vendors yet: if yours flags it, tell us in Issues. The code is public and the file is built on GitHub. If you are not convinced, do not
install it, or build it yourself.

**What is new:**

- **Arrange the panel your way:** its boxes can be moved, stretched and removed, like the ones on videos. **Reset boxes** puts them
  back in place.
- **Web page on the screen:** type the address in the settings. Needs Microsoft Edge.
- **Mirror a window:** the tray menu copies an open window to the screen.
  The web page and the mirrored window are meant for checking progress, alerts or notifications, **not for watching videos**: they are
  copied at fewer than 20 frames per second, so a video looks choppy. For videos, add them in the settings: they play smoothly that way.
- **Game FPS,** on the panel and in themes. Needs RivaTuner Statistics Server running.
- **Choose the disk** shown by themes and used for the temperature.
- **NVIDIA and Intel graphics cards,** through LibreHardwareMonitor. **Untested:** we do not have one. If you do, tell us how it goes.
- **Animated previews** in the settings and the editor.

**Showing FPS requires RivaTuner (new):** it is a separate free program and must be running while you play. Without it everything
else works the same and FPS are shown as “—”. Get it from [Guru3D](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/), its official
page, or in a Terminal window: `winget install Guru3D.RTSS`. Tested with RivaTuner 7.3.7 and Cuphead.

**Close it before playing online games with anti-cheat** (Helldivers 2, for example): it may conflict with it and stop the game from starting.

Slideshows need ffmpeg, like videos. HEIC photos also need the HEIF and HEVC extensions from the Microsoft Store.

GPU stats have been tested with an AMD card. CPU stats other than usage need LibreHardwareMonitor and have been tested with a Ryzen.

**Which screen it is for:** only the 8.8" one (1920x480). It has been tested with a single unit, `chs_88inch.dev1_rom1.90`. We do not have any other models, so we cannot test them: other sizes are not supported, and an 8.8" screen with a different firmware version might fail.

**How to use it, without building anything (64-bit Windows 11):**

1. Download `panel-turzx-windows-x64.zip` and unzip it.
2. Close the screen's original software.
3. Open `panel-turzx.exe`. An icon appears next to the clock; everything is controlled from there.

Windows may warn that it does not recognise the program, because it is not signed. Open it with *More info → Run anyway*.

Adding videos requires ffmpeg. In a Terminal window: `winget install Gyan.FFmpeg.Essentials`

Código fuente / Source code: https://github.com/inzar/panel-turzx
