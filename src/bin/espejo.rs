// SPDX-License-Identifier: GPL-3.0-or-later
//! Copia una ventana visible en la pantalla TURZX de 8,8" (1920x480, por USB).
//!
//!   espejo                          lista las ventanas
//!   espejo brave                    copia la ventana cuyo título contiene "brave" (Ctrl+C para salir)
//!   espejo brave --segundos 15      prueba de 15 s y muestra los fotogramas por segundo
//!   espejo brave --imagen foto.png  guarda un fotograma, sin usar la pantalla
//!   espejo --medir                  mide la velocidad de la pantalla con una imagen de prueba
use image::{Rgb, RgbImage, imageops};
use panel_turzx::pantalla::{ALTO, ANCHO, Pantalla, cambios};
use panel_turzx::ventana::{Captura, ventanas};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows::core::BOOL;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

// Ctrl+C solo marca la salida: cortar un envío a medias atasca la pantalla
static SALIR: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn al_salir(_: u32) -> BOOL {
    SALIR.store(true, Relaxed);
    true.into()
}

fn medir(p: &mut Pantalla) -> io::Result<()> {
    // borde amarillo, bloque blanco a la izquierda y rojo a la derecha, para ver si sale bien colocada
    let mut base = RgbImage::from_pixel(ANCHO, ALTO, Rgb([255, 255, 0]));
    for (x, y, w, h, color) in
        [(6, 6, ANCHO - 12, ALTO - 12, [0, 40, 90]), (60, 160, 300, 160, [255; 3]), (1560, 160, 300, 160, [255, 0, 0])]
    {
        imageops::replace(&mut base, &RgbImage::from_pixel(w, h, Rgb(color)), x, y);
    }
    let t = Instant::now();
    p.completa(&base)?;
    println!("imagen completa: {:.2} s", t.elapsed().as_secs_f64());
    for (w, h) in [(1500, 480), (853, 480), (480, 270), (200, 100)] {
        let (mut tiempos, mut repetidas) = (Vec::new(), 0);
        for i in 0..5 {
            let mut cuadro = base.clone();
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                cuadro.put_pixel((x + i * 8) % w, y, *base.get_pixel(x, y));
            }
            let t = Instant::now();
            repetidas += !p.parcial(&cuadro, (0, 0, w, h))? as u32;
            tiempos.push(t.elapsed().as_secs_f64());
        }
        tiempos.sort_by(f64::total_cmp);
        println!("zona {w}x{h}: {:.0} ms = {:.1} fps, repetidas: {repetidas}", tiempos[2] * 1000.0, 1.0 / tiempos[2]);
    }
    p.completa(&base)
}

fn copiar(captura: &mut Captura, hwnd: HWND, mut anterior: RgbImage, segundos: f64) -> io::Result<()> {
    let mut pantalla = Pantalla::new()?;
    pantalla.completa(&anterior)?;
    let (inicio, mut enviados) = (Instant::now(), 0);
    while !SALIR.load(Relaxed) && inicio.elapsed().as_secs_f64() < segundos {
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            println!("La ventana se ha cerrado.");
            break;
        }
        if let Some(actual) = captura.imagen((ANCHO, ALTO), 0)?
            && let Some(zona) = cambios(&anterior, &actual, (0, ANCHO))
        {
            pantalla.mostrar(&actual, zona)?;
            anterior = actual;
            enviados += 1;
        } else {
            sleep(Duration::from_millis(30));
        }
    }
    let t = inicio.elapsed().as_secs_f64();
    println!("{enviados} fotogramas en {t:.1} s = {:.1} fps", enviados as f64 / t);
    Ok(())
}

fn ejecutar() -> Res<()> {
    let (mut titulo, mut segundos, mut imagen, mut prueba) = (None, f64::INFINITY, None, false);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--segundos" => segundos = args.next().ok_or("falta el número de segundos")?.parse()?,
            "--imagen" => imagen = Some(args.next().ok_or("falta el nombre de la imagen")?),
            "--medir" => prueba = true,
            _ if a.starts_with('-') || titulo.is_some() => return Err(format!("opción desconocida: {a}").into()),
            _ => titulo = Some(a),
        }
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        SetConsoleCtrlHandler(Some(al_salir), true)?;
    }
    if prueba {
        return Ok(medir(&mut Pantalla::new()?)?);
    }
    let abiertas = ventanas()?;
    let Some(titulo) = titulo else {
        abiertas.iter().for_each(|(_, t)| println!("{t}"));
        return Ok(());
    };
    let (hwnd, nombre) = abiertas
        .into_iter()
        .find(|(_, t)| t.to_lowercase().contains(&titulo.to_lowercase()))
        .ok_or_else(|| format!("No hay ninguna ventana visible con {titulo:?} en el título."))?;
    let mut captura = Captura::new(hwnd)?;
    // la primera tarda un poco
    let mut foto = None;
    for _ in 0..50 {
        sleep(Duration::from_millis(20));
        foto = captura.imagen((ANCHO, ALTO), 0)?;
        if foto.is_some() {
            break;
        }
    }
    let foto = foto.ok_or("Esa ventana está minimizada: ábrela y vuelve a probar.")?;
    if let Some(ruta) = imagen {
        return Ok(foto.save(ruta)?);
    }
    println!("Copiando: {nombre}");
    Ok(copiar(&mut captura, hwnd, foto, segundos)?)
}

fn main() {
    if let Err(e) = ejecutar() {
        match e.downcast_ref::<io::Error>().map(io::Error::kind) {
            Some(io::ErrorKind::TimedOut | io::ErrorKind::WriteZero) => {
                eprintln!("La pantalla está atascada: desconéctala 10 segundos, conéctala y vuelve a probar.")
            }
            Some(_) => eprintln!("{e}\nSi el panel está en marcha, páralo antes: solo un programa puede usar la pantalla."),
            None => eprintln!("{e}"),
        }
        std::process::exit(1);
    }
}
