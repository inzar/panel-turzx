// SPDX-License-Identifier: GPL-3.0-or-later
//! Convierte vídeos del PC al formato que reproduce la pantalla.
use crate::trf;
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::process::{Child, Command, Stdio};

const SIN_VENTANA_Y_BAJA_PRIORIDAD: u32 = 0x0800_0000 | 0x0000_4000;

/// Nombre para la tarjeta: la pantalla separa la lista con "/" y solo es seguro el ASCII.
pub fn nombre_seguro(archivo: &Path) -> String {
    let base = archivo.file_stem().unwrap_or_default().to_string_lossy();
    let limpio: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(40).collect();
    if limpio.is_empty() { "video".into() } else { limpio }
}

/// Abre ffmpeg o ffprobe sin ventana.
fn lanzar(programa: &str, args: &[&OsStr]) -> io::Result<Child> {
    let abrir = |ruta: PathBuf| {
        let mut c = Command::new(ruta);
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c.creation_flags(SIN_VENTANA_Y_BAJA_PRIORIDAD).spawn()
    };
    abrir(programa.into())
        .or_else(|e| abrir(carpeta_de_winget().ok_or(e)?.join(programa).with_extension("exe")))
        .map_err(|e| io::Error::other(trf!("No encuentro {programa}: {e}", "{programa} not found: {e}")))
}

/// Segundos que dura, o None si el archivo no lo dice.
pub fn duracion(origen: &Path) -> Option<f64> {
    let mut args = ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"].map(OsStr::new).to_vec();
    args.push(origen.as_ref());
    let r = lanzar("ffprobe", &args).ok()?.wait_with_output().ok()?;
    String::from_utf8_lossy(&r.stdout).trim().parse().ok().filter(|&d| d > 0.0)
}

/// Recién instalado, el PATH nuevo aún no llega a los programas abiertos: ...\Packages\Gyan.FFmpeg...\ffmpeg-9.1...\bin
fn carpeta_de_winget() -> Option<PathBuf> {
    let paquetes = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Microsoft/WinGet/Packages");
    let carpetas = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten();
    carpetas(paquetes)
        .filter(|p| p.file_name().to_string_lossy().starts_with("Gyan.FFmpeg"))
        .flat_map(|p| carpetas(p.path()))
        .map(|v| v.path().join("bin"))
        .find(|b| b.join("ffmpeg.exe").exists())
}

/// Un fotograma del vídeo, reducido para verlo en una ventana.
/// Cabe en `hueco`.
pub fn fotograma(origen: &Path, segundo: f64, hueco: (u32, u32)) -> io::Result<image::RgbImage> {
    let segundo = segundo.to_string();
    let mut args = ["-nostdin", "-v", "error", "-ss", &segundo, "-i"].map(OsStr::new).to_vec();
    args.push(origen.as_ref());
    let filtro = &format!("scale={}:{}:force_original_aspect_ratio=decrease,setsar=1", hueco.0, hueco.1);
    args.extend(["-map", "0:v:0", "-frames:v", "1", "-vf", filtro, "-c:v", "bmp", "-f", "image2pipe", "pipe:1"].map(OsStr::new));
    let r = lanzar("ffmpeg", &args)?.wait_with_output()?;
    let error = String::from_utf8_lossy(&r.stderr);
    image::load_from_memory(&r.stdout)
        .map(|i| i.into_rgb8())
        .map_err(|_| io::Error::other(trf!("No se pudo leer el vídeo: {}", "Could not read the video: {}", error.lines().last().unwrap_or("?"))))
}

/// Recorta el vídeo para llenar la pantalla, lo gira a la orientación interna y le quita el sonido.
/// `giro` son los cuartos de vuelta a la derecha de lo que se mira a la posición horizontal; impar = de pie.
/// `corte` es la parte de lo que sobra que se quita por arriba (o por la izquierda), de 0 a 1.
/// Si se activa `cancelar`, para y devuelve un error Interrupted.
/// `avance` recibe la parte hecha, de 0 a 1, si se sabe cuánto dura.
pub fn convertir(origen: &Path, destino: &Path, corte: f64, giro: u8, cancelar: &AtomicBool, mut avance: impl FnMut(f64)) -> io::Result<()> {
    let (w, h) = if giro % 2 == 0 { (1920, 480) } else { (480, 1920) };
    // el giro más el cuarto de vuelta de la orientación interna
    let vuelta = ["transpose=1", "hflip,vflip", "transpose=2", "null"][giro as usize % 4];
    let filtro = &format!(
        "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}:(iw-ow)*{corte}:(ih-oh)*{corte},setsar=1,fps=30,{vuelta}"
    );
    let total = duracion(origen);
    let mut args = ["-nostdin", "-hide_banner", "-loglevel", "error", "-progress", "pipe:1", "-y", "-i"].map(OsStr::new).to_vec();
    args.push(origen.as_ref());
    args.extend(
        ["-map", "0:v:0", "-vf", filtro, "-c:v", "libx264", "-profile:v", "main", "-pix_fmt", "yuv420p", "-crf", "23", "-g", "30", "-movflags", "+faststart"]
            .map(OsStr::new),
    );
    args.push(destino.as_ref());
    let mut hijo = lanzar("ffmpeg", &args)?;
    // en otro hilo: si se llenara la salida de errores, ffmpeg se quedaría esperando
    let mut errores = hijo.stderr.take().unwrap();
    let errores = std::thread::spawn(move || {
        let mut texto = Vec::new();
        let _ = errores.read_to_end(&mut texto);
        String::from_utf8_lossy(&texto).into_owned()
    });
    for linea in BufReader::new(hijo.stdout.take().unwrap()).lines() {
        if cancelar.load(Relaxed) {
            hijo.kill()?;
            hijo.wait()?;
            return Err(io::ErrorKind::Interrupted.into());
        }
        let hecho = linea?.strip_prefix("out_time_us=").and_then(|us| us.parse::<f64>().ok());
        if let (Some(us), Some(total)) = (hecho, total) {
            avance((us / 1e6 / total).clamp(0.0, 1.0));
        }
    }
    if hijo.wait()?.success() {
        return Ok(());
    }
    let errores = errores.join().unwrap_or_default();
    Err(io::Error::other(trf!("No se pudo convertir: {}", "Could not convert: {}", errores.lines().last().unwrap_or("?"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Necesita ffmpeg.
    #[test]
    #[ignore]
    fn conversion() {
        let (origen, destino) = (std::env::temp_dir().join("turzx-p.avi"), std::env::temp_dir().join("turzx-p.mp4"));
        let mut args = ["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=60:duration=20"].map(OsStr::new).to_vec();
        args.push(origen.as_ref());
        assert!(lanzar("ffmpeg", &args).unwrap().wait_with_output().unwrap().status.success());
        let mut avances = Vec::new();
        convertir(&origen, &destino, 0.5, 0, &AtomicBool::new(false), |a| avances.push(a)).unwrap();
        println!("{avances:.2?}");
        assert!(avances.is_sorted() && avances.len() > 2 && avances.last().unwrap() > &0.95);
        assert!((duracion(&destino).unwrap() - 20.0).abs() < 0.2);
        let r = convertir(&origen, &destino, 0.5, 0, &AtomicBool::new(true), |_| ());
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::Interrupted);
        std::fs::remove_file(&destino).unwrap(); // ffmpeg ya no lo tiene abierto
        // franja de arriba roja, el resto azul: con corte 0 sale roja y con 1 azul
        let mitades = "color=blue:size=640x360:duration=1,drawbox=h=160:color=red:t=fill";
        let mut args = ["-loglevel", "error", "-y", "-f", "lavfi", "-i", mitades].map(OsStr::new).to_vec();
        args.push(origen.as_ref());
        lanzar("ffmpeg", &args).unwrap().wait_with_output().unwrap();
        for (corte, canal) in [(0.0, 0), (1.0, 2)] {
            convertir(&origen, &destino, corte, 0, &AtomicBool::new(false), |_| ()).unwrap();
            let f = fotograma(&destino, 0.0, (960, 540)).unwrap();
            assert!(f.pixels().all(|p| p[canal] > 150), "corte {corte}");
        }
        // en cada postura, dónde acaba en la orientación interna la mitad roja (izquierda, o arriba si está de pie)
        for (giro, tamano, caja, arriba) in
            [(0, "1920x480", "w=960:h=480", true), (1, "480x1920", "w=480:h=960", false), (2, "1920x480", "w=960:h=480", false), (3, "480x1920", "w=480:h=960", true)]
        {
            let fuente = format!("color=blue:size={tamano}:duration=0.2,drawbox={caja}:color=red:t=fill");
            let mut args = ["-loglevel", "error", "-y", "-f", "lavfi", "-i", &fuente].map(OsStr::new).to_vec();
            args.push(origen.as_ref());
            lanzar("ffmpeg", &args).unwrap().wait_with_output().unwrap();
            convertir(&origen, &destino, 0.5, giro, &AtomicBool::new(false), |_| ()).unwrap();
            let f = fotograma(&destino, 0.0, (480, 1920)).unwrap();
            assert_eq!(f.dimensions(), (480, 1920));
            assert_eq!(f.get_pixel(240, 300)[0] > 150, arriba, "giro {giro}");
            assert_eq!(f.get_pixel(240, 1600)[0] > 150, !arriba, "giro {giro}");
        }
        std::fs::write(&origen, "esto no es un vídeo").unwrap();
        println!("{}", convertir(&origen, &destino, 0.5, 0, &AtomicBool::new(false), |_| ()).unwrap_err());
    }

    #[test]
    fn nombres() {
        assert_eq!(nombre_seguro(Path::new("C:/v/Mi vídeo/año 1.mkv")), "a_o_1");
        assert_eq!(nombre_seguro(Path::new("")), "video");
        assert_eq!(nombre_seguro(Path::new(&"a".repeat(99))).len(), 40);
    }
}
