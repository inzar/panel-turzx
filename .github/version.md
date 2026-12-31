## Español

Panel y vídeos para la pantalla USB TURZX / Turing de 8,8". Software libre (GPL-3.0-or-later), sin garantía.

**Aviso sobre los antivirus:** Kaspersky podía borrar el programa. El 31 de diciembre de 2026 nos confirmó que era una detección falsa
de la v0.8.0 y que la corregirá. Si todavía te lo borra, actualiza el antivirus. Aún no hemos avisado a otros antivirus: si el tuyo lo
marca, cuéntanoslo en Issues. El código es público y el archivo se compila en GitHub. Si no te convence, no lo instales, o compílalo tú.

**Novedades:**

- **FPS del juego sin RivaTuner:** los cuenta el propio programa.
- **Los ajustes recuerdan** que la página web y la ventana clonada son para avisos y progresos, no para ver vídeos.

**FPS de los juegos**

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

- **Game FPS without RivaTuner:** the program counts them itself.
- **The settings remind you** that the web page and the mirrored window are for alerts and progress, not for watching videos.

**Game FPS**

Panel TURZX itself counts the frames that Windows records for each game. **RivaTuner is no longer needed**, nor any other program,
and it does not get inside the game. It works for DirectX games, and counts those of the window in front.

Tested with Cuphead, Helldivers 2 and Battlefield 6 on a single PC. The last two have anti-cheat and worked in short tests, but we
cannot guarantee that none will object.

**If FPS are shown as “—” with a game in front,** a Windows permission may be missing. Open Terminal as administrator, type this, then
sign out of Windows and back in:

```
Add-LocalGroupMember -SID S-1-5-32-559 -Member $env:USERNAME
```

Vulkan and OpenGL games may not be counted. For those you can open [RivaTuner](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/); while it is running, its FPS are the ones
shown. Close it before playing online games with anti-cheat, and never while a game is running: the game may crash.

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
