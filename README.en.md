# Panel for the 8.8" TURZX screen

[Español](README.md) | **English**

**Free software** for Windows that replaces the original program of the 8.8" TURZX / Turing Smart Screen USB display
(1920x480). It shows the time, what is playing and the state of your PC, and plays background videos with that
information on top.

The program is in Spanish if Windows is in Spanish, and in English otherwise. The code comments are in Spanish.

![Horizontal panel](capturas/panel.png)

## Which screen it is for

**Only the 8.8" TURZX / Turing USB screen (1920x480).** It was made and tested with a single unit, the one that
identifies itself as `chs_88inch.dev1_rom1.90`.

**We do not have any other models**, so we cannot test them or tell whether they work. Other sizes (3.5", 5", 2.1"...)
are not supported, and an 8.8" screen with a different firmware version might fail. If you try one, please say in
[Issues](https://github.com/inzar/panel-turzx/issues) which model it is and what happened.

## What it does

- **Panel:** time and date, current song with cover art, and the PC stats you choose: usage, temperature,
  clock and power of CPU and GPU, memory, disks, network, volume and the weather. Horizontal or vertical.
- **Background videos:** converts them, uploads them to the screen (or its SD card) and plays them in a loop.
- **Editor:** choose which strip of the video is shown, and move, stretch or hide the clock, the PC stats and the music.
- **Themes from the original program:** opens the 8.8" `.turtheme` files you already have, with live data. For now,
  background, video, texts, bars, circles, hands and charts. It puts the theme, its video and its fonts in a single file.
- **Settings window:** every option, with a preview before you apply it. It opens from the icon next to the clock.
- Shows titles in Japanese, Korean and Chinese using the fonts that come with Windows.

![Video editor](capturas/editor.png)

## Requirements

| | What for | Required? |
|---|---|---|
| Windows 11 | Not tested on Windows 10 | Yes |
| 8.8" TURZX USB screen | **Only tested with `chs_88inch.dev1_rom1.90`**; other models may not work | Yes |
| [Rust](https://rustup.rs) and the Visual Studio C++ build tools | Building the program yourself | Not if you download it |
| [ffmpeg](https://ffmpeg.org): `winget install Gyan.FFmpeg.Essentials` | Adding videos | Only for videos |
| [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) | CPU temperature, clock and power (Ryzen). Run it as administrator with its web server on port 8085 | No |
| AMD graphics card with its driver | GPU stats. NVIDIA and Intel cards are read through LibreHardwareMonitor, **untested**: we do not have one | No |
| [RivaTuner Statistics Server](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/) | FPS of Vulkan or OpenGL games; DirectX games do not need it | No |
| Microsoft Edge | Showing web pages | No |
| microSD card in the screen | Storing more videos: without it there is room for about 68 MB | No |

If something optional is missing, everything else still works and that value is shown as "—".

### Game FPS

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

## Install

1. Download `panel-turzx-windows-x64.zip` from the [latest release](https://github.com/inzar/panel-turzx/releases/latest) and unzip it.
2. Close the original software: only one program can use the screen.
3. Open `panel-turzx.exe`. An icon appears next to the clock.

Windows may warn that it does not recognise the program, because it is not signed: *More info → Run anyway*.
To start it when you log in, put a shortcut in the folder opened by `Win+R` → `shell:startup`.

**Note about antivirus programs:** Kaspersky could delete the program. On December 31, 2026 it confirmed to us that this was a false
detection of v0.8.0 and that it will be fixed. If it still deletes it, update your antivirus. We have not contacted other antivirus
vendors yet: if yours flags it, tell us in Issues. The code is public and the file is built on GitHub. If you are not convinced, do not
install it, or build it yourself.

### Build it yourself

```
git clone https://github.com/inzar/panel-turzx
cd panel-turzx
cargo build --release
```

The program is created at `target\release\panel-turzx.exe`.

## Use

Click the icon next to the clock to open the settings. The top shows how it would look; the screen does not change until
you press **Apply**. Right-click for a short menu to switch videos or exit.
When it starts again, the program goes back to whatever was showing last.

- **What is shown:** the panel, a video or a theme. Add videos, edit their boxes, and delete one or all of them there.
- **Photo slideshow:** when adding, pick several at once (JPG, PNG, WebP, BMP, iPhone HEIC or GIF, which move). They play in name order, 3 to 60 seconds each, and are
  shown whole, centred or resting on the side you choose. *Edit* changes an existing slideshow if the photos are still on the PC. Its
  window lets you reorder them by dragging the thumbnails, and add or remove some. They are stored on the screen as a video, so this needs ffmpeg too.
- **Location:** tells where the chosen item is stored and opens its folder. Themes are on the PC; videos and slideshows are on the
  screen, which Windows cannot open, so it opens the folder of the original file.
- **Over the video:** whether the clock, the stats and the music are shown.
- **PC stats:** which ones are shown, on the panel and over the videos.
- **Disk:** the one whose temperature is shown, and the one used by themes that do not name a letter.
- **Web page:** opens in a separate Edge window, without your accounts or extensions, and is mirrored on the screen even when
  another window covers it. Do not minimise it; it closes when you choose something else.
- **Mirror a window** (tray menu): copies an open window until it is closed. Browsers stop updating when fully covered by another
  window, and a minimised window keeps its last picture.
  The web page and the mirrored window are meant for checking progress, alerts or notifications, **not for watching videos**: they are
  copied at fewer than 20 frames per second, so a video looks choppy. For videos, add them in the settings: they play smoothly that way.
- **Brightness:** how bright it is, and the hours when it turns itself off.
- **Orientation:** horizontal, vertical, and both flipped upside down. A video is flipped
  instantly, using the same file; switching it between horizontal and vertical needs another one, because a different
  part of the picture is shown.
- **Exit:** quit.

In the editor, boxes snap into line by themselves; hold Shift to move them freely. It also works for the panel, which keeps one layout per orientation. **Reset boxes** puts them back in place.

Settings are stored in `%LOCALAPPDATA%\panel-turzx`. Themes are in its `temas` folder. Those `.turtheme` files carry
everything inside: copy them to another PC and add them there, with no other files.

To force a language, set the environment variable `PANEL_TURZX_IDIOMA` to `en` or `es`.

## Known limitations

- The screen freezes while a video is uploading. You can cancel it; the screen takes up to about 15 seconds to let go.
- FPS of Vulkan or OpenGL games may be shown as “—” without RivaTuner. The CPU fan and the water pump need the motherboard enabled in
  LibreHardwareMonitor (*File → Hardware → Motherboard*), and the disk temperature needs an NVMe disk.
- In themes, some animations are not shown yet; you are told what is missing when
  you add one. Themes and their fonts are not included: they belong to their authors.
- The weather comes from [open-meteo.com](https://open-meteo.com) (CC BY 4.0 data). It is only contacted if you type a city in
  the settings and its box is being shown, and only the city is sent. Type “city, region, country”; region and country are
  only needed if several cities share the name: “Córdoba, Spain”.
- HEIC photos need two extensions from the Microsoft Store: *HEIF Image Extensions* and *HEVC Video Extensions*.
- Videos play without sound.
- `espejo.exe`, which mirrors a window on the screen, is experimental.

## Tests

`cargo test`. The ones that use the screen or ffmpeg are run separately, with the panel closed:
`cargo test --release --lib -- --ignored --test-threads=1`

## Credits

The screen protocol is taken from
[turing-smart-screen-python](https://github.com/mathoudebine/turing-smart-screen-python) (GPL-3.0-or-later).
The other projects consulted are listed in the [Spanish README](README.md#créditos).

Unofficial project, not affiliated with the manufacturer. Made with help from Claude Code.

## License: free software

You can use this program for any purpose, study it, modify it and share it, with or without changes.
If you distribute a version, it must remain free: under the same license and with its source code.

Released under the [GNU General Public License, version 3 or later](LICENSE) (GPL-3.0-or-later),
with no warranty of any kind.
