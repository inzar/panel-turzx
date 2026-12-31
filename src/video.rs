// SPDX-License-Identifier: GPL-3.0-or-later
//! Convierte vídeos del PC al formato que reproduce la pantalla.
use crate::idioma::tr;
use crate::trf;
use std::ffi::OsStr;
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageReader, Rgb, RgbImage, RgbaImage, imageops};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::process::{Child, Command, Stdio};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
use windows::Storage::FileAccessMode;
use windows::Storage::Streams::FileRandomAccessStream;

const SIN_VENTANA_Y_BAJA_PRIORIDAD: u32 = 0x0800_0000 | 0x0000_4000;

/// Nombre para la tarjeta: la pantalla separa la lista con "/" y solo es seguro el ASCII.
pub fn nombre_seguro(archivo: &Path) -> String {
    let base = archivo.file_stem().unwrap_or_default().to_string_lossy();
    let limpio: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(40).collect();
    if limpio.is_empty() { "video".into() } else { limpio }
}

/// Abre ffmpeg o ffprobe sin ventana.
fn lanzar(programa: &str, args: &[&OsStr]) -> io::Result<Child> {
    lanzar_con(programa, args, Stdio::null)
}

fn lanzar_con(programa: &str, args: &[&OsStr], entrada: fn() -> Stdio) -> io::Result<Child> {
    let abrir = |ruta: PathBuf| {
        let mut c = Command::new(ruta);
        c.args(args).stdin(entrada()).stdout(Stdio::piped()).stderr(Stdio::piped());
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

const CODIFICAR: [&str; 12] = ["-c:v", "libx264", "-profile:v", "main", "-pix_fmt", "yuv420p", "-crf", "23", "-g", "30", "-movflags", "+faststart"];
/// Fotogramas en los que una foto se mezcla con la siguiente.
const FUNDIDO: usize = 20;
/// Separa las fotos de un pase; no puede salir en un nombre de Windows.
pub const ENTRE_FOTOS: char = '|';

fn es_gif(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}

/// Si puede ir en un pase.
pub fn es_foto(p: &Path) -> bool {
    es_gif(p) || p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "webp", "bmp", "heic", "heif"].iter().any(|f| e.eq_ignore_ascii_case(f)))
}

/// Las fotos de un pase, o None si es un vídeo. Un GIF solo es un vídeo.
pub fn fotos(origen: &str) -> Option<Vec<PathBuf>> {
    let todas: Vec<_> = origen.split(ENTRE_FOTOS).map(PathBuf::from).collect();
    (todas.iter().all(|p| es_foto(p)) && !(todas.len() == 1 && es_gif(&todas[0]))).then_some(todas)
}

/// Lo contrario de `fotos`.
pub fn juntar(fotos: &[PathBuf]) -> String {
    fotos.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(&ENTRE_FOTOS.to_string())
}

/// Una foto entera, derecha, y ella misma desenfocada para lo que sobra. Si casi lo llena todo, solo hay fondo.
pub struct Foto {
    fondo: RgbImage,
    encima: Option<RgbImage>,
}

impl Foto {
    /// Lo que sobra a lo ancho y a lo alto.
    pub fn sobra(&self) -> (u32, u32) {
        let (w, h) = self.fondo.dimensions();
        self.encima.as_ref().map_or((0, 0), |i| (w - i.width(), h - i.height()))
    }

    /// `lado` como en Diseno.
    pub fn en(&self, lado: f64) -> RgbImage {
        let (mut todo, (x, y)) = (self.fondo.clone(), self.sobra());
        if let Some(i) = &self.encima {
            imageops::replace(&mut todo, i, (x as f64 * lado) as i64, (y as f64 * lado) as i64);
        }
        todo
    }

    /// Cambia la imagen por otra de la misma forma, sin tocar el fondo desenfocado.
    fn cambiar(&mut self, i: &DynamicImage) {
        let ((w, h), filtro) = (self.fondo.dimensions(), imageops::FilterType::Triangle);
        match &mut self.encima {
            Some(e) => *e = sobre_negro(i.resize_exact(e.width(), e.height(), filtro)),
            None => self.fondo = sobre_negro(i.resize_to_fill(w, h, filtro)),
        }
    }
}

fn sobre_negro(i: DynamicImage) -> RgbImage {
    let i = i.into_rgba8();
    RgbImage::from_fn(i.width(), i.height(), |x, y| {
        let [r, g, b, a] = i.get_pixel(x, y).0;
        Rgb([r, g, b].map(|c| (c as u32 * a as u32 / 255) as u8))
    })
}

/// Un GIF que se repite. Se va leyendo: entero podría no caber en la memoria.
struct Gif {
    ruta: PathBuf,
    cuadros: Frames<'static>,
    foto: Foto,
    /// Milisegundos hasta los que vale el cuadro que hay puesto.
    hasta: u32,
}

impl Gif {
    fn cuadros(ruta: &Path) -> image::ImageResult<Frames<'static>> {
        Ok(GifDecoder::new(BufReader::new(std::fs::File::open(ruta)?))?.into_frames())
    }

    /// Lo deja como se ve en ese momento. True si cambió.
    fn avanzar(&mut self, ms: u32) -> io::Result<bool> {
        let mut nuevo = None;
        while ms >= self.hasta {
            let cuadro = match self.cuadros.next() {
                Some(Ok(c)) => c,
                // acabado, o cortado: otra vez desde el principio
                _ => {
                    self.cuadros = Gif::cuadros(&self.ruta).map_err(io::Error::other)?;
                    self.cuadros.next().ok_or(io::ErrorKind::InvalidData)?.map_err(io::Error::other)?
                }
            };
            let (n, d) = cuadro.delay().numer_denom_ms();
            let dura = n / d.max(1);
            self.hasta += if dura < 20 { 100 } else { dura }; // como los navegadores
            nuevo = Some(cuadro.into_buffer());
        }
        if let Some(c) = &nuevo {
            self.foto.cambiar(&c.clone().into());
        }
        Ok(nuevo.is_some())
    }
}

/// Las HEIC, que solo entiende Windows, y si tiene sus dos extensiones.
fn leer_con_windows(foto: &Path) -> Result<DynamicImage, String> {
    let leer = || {
        let entera = std::path::absolute(foto)?; // no entiende las rutas con «/»
        let flujo = FileRandomAccessStream::OpenAsync(&entera.as_os_str().into(), FileAccessMode::Read)?.join()?;
        let d = BitmapDecoder::CreateAsync(&flujo)?.join()?;
        // ya derecha y con los colores de una pantalla normal
        let puntos = d
            .GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Straight, &BitmapTransform::new()?, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::ColorManageToSRgb)?
            .join()?
            .DetachPixelData()?;
        windows::core::Result::Ok(RgbaImage::from_raw(d.OrientedPixelWidth()?, d.OrientedPixelHeight()?, puntos.to_vec()))
    };
    let falta = tr("para las HEIC, Windows necesita «Extensiones de imagen HEIF» y «Extensiones de vídeo HEVC», de Microsoft Store", "for HEIC, Windows needs “HEIF Image Extensions” and “HEVC Video Extensions”, from the Microsoft Store");
    let i = leer().map_err(|e| format!("{falta} ({})", e.message()))?;
    Ok(i.ok_or(falta)?.into())
}

fn leer_foto(foto: &Path) -> io::Result<DynamicImage> {
    let abrir = || {
        // por su contenido: hay muchas con la extensión cambiada
        let mut d = ImageReader::open(foto)?.with_guessed_format()?.into_decoder()?;
        let postura = d.orientation()?; // las del móvil vienen tumbadas
        let mut i = DynamicImage::from_decoder(d)?;
        i.apply_orientation(postura);
        image::ImageResult::Ok(i)
    };
    let de_iphone = foto.extension().is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"));
    abrir().or_else(|e| if de_iphone { leer_con_windows(foto) } else { Err(e.to_string()) }).map_err(|e| {
        let nombre = foto.file_name().unwrap_or_default().to_string_lossy();
        io::Error::other(trf!("No se pudo leer la foto «{nombre}»: {e}", "Could not read the photo “{nombre}”: {e}"))
    })
}

/// La foto en pequeño, llenando ese tamaño.
pub fn miniatura(foto: &Path, (w, h): (u32, u32)) -> io::Result<RgbImage> {
    Ok(sobre_negro(leer_foto(foto)?.resize_to_fill(w, h, imageops::FilterType::Triangle)))
}

/// Prepara una foto para una pantalla de w x h.
pub fn abrir_foto(foto: &Path, (w, h): (u32, u32)) -> io::Result<Foto> {
    let i = leer_foto(foto)?;
    let filtro = imageops::FilterType::Triangle;
    let k = (w as f64 / i.width() as f64).min(h as f64 / i.height() as f64);
    if (i.width() as f64 * k) * (i.height() as f64 * k) > 0.9 * w as f64 * h as f64 {
        return Ok(Foto { fondo: sobre_negro(i.resize_to_fill(w, h, filtro)), encima: None });
    }
    let i = sobre_negro(i.resize(w, h, filtro));
    let poco = DynamicImage::from(i.clone()).resize_to_fill(w / 8, h / 8, filtro).into_rgb8();
    let mut fondo = imageops::resize(&imageops::blur(&poco, 4.0), w, h, filtro);
    fondo.iter_mut().for_each(|c| *c /= 2);
    Ok(Foto { fondo, encima: Some(i) })
}

/// Un vídeo con las fotos una detrás de otra, `segundos` cada una, sin salto al volver a empezar. Lo demás, como en `convertir`.
pub fn convertir_fotos(fotos: &[PathBuf], destino: &Path, segundos: u32, lado: f64, giro: u8, cancelar: &AtomicBool, mut avance: impl FnMut(f64)) -> io::Result<()> {
    let por_foto = segundos as usize * 30;
    let girada = |foto: &Foto| {
        let foto = foto.en(lado);
        match giro % 4 {
            0 => imageops::rotate90(&foto),
            1 => imageops::rotate180(&foto),
            2 => imageops::rotate270(&foto),
            _ => foto,
        }
    };
    let leer = |i: usize| {
        let ruta = &fotos[i];
        let foto = abrir_foto(ruta, if giro % 2 == 0 { (1920, 480) } else { (480, 1920) })?;
        let imagen = girada(&foto);
        // con la extensión cambiada no se mueve, pero se ve
        let gif = if es_gif(ruta) { Gif::cuadros(ruta).ok() } else { None };
        Ok::<_, io::Error>((imagen, gif.map(|cuadros| Gif { ruta: ruta.clone(), cuadros, foto, hasta: 0 })))
    };
    let (primera, mut gif) = leer(0)?;
    let mut args = ["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "480x1920", "-r", "30", "-i", "pipe:0"].map(OsStr::new).to_vec();
    args.extend(CODIFICAR.map(OsStr::new));
    args.push(destino.as_ref());
    let mut hijo = lanzar_con("ffmpeg", &args, Stdio::piped)?;
    let errores = recoger_errores(&mut hijo);
    let mut entrada = hijo.stdin.take().unwrap();
    let mut mandar = || {
        let mut esta = primera.clone();
        for i in 0..fotos.len() {
            let (siguiente, otro_gif) = if i + 1 < fotos.len() { leer(i + 1)? } else { (primera.clone(), None) };
            for n in 0..por_foto {
                if cancelar.load(Relaxed) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                if let Some(g) = &mut gif
                    && g.avanzar((n * 1000 / 30) as u32)?
                {
                    esta = girada(&g.foto);
                }
                let mezcla = (n + FUNDIDO).saturating_sub(por_foto) as u32;
                if mezcla == 0 || fotos.len() == 1 {
                    entrada.write_all(&esta)?;
                } else {
                    let total = FUNDIDO as u32;
                    let cuadro: Vec<u8> = esta.iter().zip(siguiente.iter()).map(|(&a, &b)| ((a as u32 * (total - mezcla) + b as u32 * mezcla) / total) as u8).collect();
                    entrada.write_all(&cuadro)?;
                }
                avance((i * por_foto + n + 1) as f64 / (fotos.len() * por_foto) as f64);
            }
            (esta, gif) = (siguiente, otro_gif);
        }
        Ok(())
    };
    let r: io::Result<()> = mandar();
    match r {
        // si ffmpeg se cerró, lo que cuenta es lo que dijo
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            let _ = hijo.kill();
            hijo.wait()?;
            Err(e)
        }
        _ => {
            drop(entrada);
            terminar(hijo, errores)
        }
    }
}

type Errores = std::thread::JoinHandle<String>;

/// En otro hilo: si se llenara la salida de errores, ffmpeg se quedaría esperando.
fn recoger_errores(hijo: &mut Child) -> Errores {
    let mut errores = hijo.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut texto = Vec::new();
        let _ = errores.read_to_end(&mut texto);
        String::from_utf8_lossy(&texto).into_owned()
    })
}

fn terminar(mut hijo: Child, errores: Errores) -> io::Result<()> {
    if hijo.wait()?.success() {
        return Ok(());
    }
    let errores = errores.join().unwrap_or_default();
    Err(io::Error::other(trf!("No se pudo convertir: {}", "Could not convert: {}", errores.lines().last().unwrap_or("?"))))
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
    args.extend(["-map", "0:v:0", "-vf", filtro].into_iter().chain(CODIFICAR).map(OsStr::new));
    args.push(destino.as_ref());
    let mut hijo = lanzar("ffmpeg", &args)?;
    let errores = recoger_errores(&mut hijo);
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
    terminar(hijo, errores)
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

    /// Necesita ffmpeg.
    #[test]
    #[ignore]
    fn pase_de_fotos() {
        let en = |n: &str| std::env::temp_dir().join(n);
        let (roja, azul, destino) = (en("turzx-1.png"), en("turzx-2.jpg"), en("turzx-f.mp4"));
        // la mitad izquierda verde, para ver que cada postura la gira como los vídeos
        RgbImage::from_fn(300, 200, |x, _| image::Rgb(if x < 150 { [0, 200, 0] } else { [200, 0, 0] })).save(&roja).unwrap();
        RgbImage::from_pixel(200, 300, image::Rgb([0, 0, 200])).save(&azul).unwrap();
        let fotos = [roja, azul];
        for (giro, verde) in [(0, (240, 800)), (1, (400, 960)), (2, (240, 1100)), (3, (80, 960))] {
            let mut avances = Vec::new();
            convertir_fotos(&fotos, &destino, 10, 0.5, giro, &AtomicBool::new(false), |a| avances.push(a)).unwrap();
            assert!(avances.is_sorted() && avances.last() == Some(&1.0));
            assert!((duracion(&destino).unwrap() - 20.0).abs() < 0.1);
            let f = |s| fotograma(&destino, s, (480, 1920)).unwrap();
            assert!(f(5.0).get_pixel(verde.0, verde.1)[1] > 150, "giro {giro}");
            assert!(f(15.0).get_pixel(240, 960)[2] > 150);
            assert!(f(19.95).get_pixel(240, 960)[2] < 60); // al final ya ha vuelto a la primera
        }
        convertir_fotos(&fotos, &destino, 3, 0.5, 0, &AtomicBool::new(false), |_| ()).unwrap();
        assert!((duracion(&destino).unwrap() - 6.0).abs() < 0.1);
        // un GIF en segundo lugar, rojo y verde cada medio segundo
        let gif = en("turzx-3.gif");
        let cuadro = |c| image::Frame::from_parts(image::RgbaImage::from_pixel(200, 200, image::Rgba(c)), 0, 0, image::Delay::from_numer_denom_ms(500, 1));
        image::codecs::gif::GifEncoder::new(std::fs::File::create(&gif).unwrap()).encode_frames([cuadro([220, 0, 0, 255]), cuadro([0, 220, 0, 255])]).unwrap();
        convertir_fotos(&[fotos[1].clone(), gif.clone()], &destino, 3, 0.5, 0, &AtomicBool::new(false), |_| ()).unwrap();
        let verde = |s| fotograma(&destino, s, (480, 1920)).unwrap().get_pixel(240, 960)[1] > 150;
        assert_eq!([3.2, 3.7, 4.2, 4.7].map(verde), [false, true, false, true]);
        std::fs::remove_file(gif).unwrap();
        let r = convertir_fotos(&fotos, &destino, 3, 0.5, 0, &AtomicBool::new(true), |_| ());
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::Interrupted);
        std::fs::write(&fotos[1], "esto no es una foto").unwrap();
        println!("{}", convertir_fotos(&fotos, &destino, 3, 0.5, 0, &AtomicBool::new(false), |_| ()).unwrap_err());
        std::fs::remove_file(&destino).unwrap();
    }

    #[test]
    fn gif_en_un_pase() {
        let archivo = std::env::temp_dir().join("turzx-pase.gif");
        let cuadro = |c| image::Frame::from_parts(image::RgbaImage::from_pixel(60, 60, image::Rgba(c)), 0, 0, image::Delay::from_numer_denom_ms(200, 1));
        image::codecs::gif::GifEncoder::new(std::fs::File::create(&archivo).unwrap()).encode_frames([cuadro([250, 0, 0, 255]), cuadro([0, 0, 250, 255])]).unwrap();
        let foto = abrir_foto(&archivo, (400, 100)).unwrap();
        let mut g = Gif { ruta: archivo.clone(), cuadros: Gif::cuadros(&archivo).unwrap(), foto, hasta: 0 };
        let mut rojo = |ms| (g.avanzar(ms).unwrap(), g.foto.en(0.5).get_pixel(200, 50)[0] > 150);
        // cambia a los 200 ms y a los 400 vuelve a empezar
        assert_eq!([0, 100, 200, 399, 400, 5000].map(&mut rojo), [(true, true), (false, true), (true, false), (false, false), (true, true), (true, false)]);
        std::fs::remove_file(archivo).unwrap();
    }

    #[test]
    fn apoyar_una_foto() {
        let archivo = std::env::temp_dir().join("turzx-lado.png");
        RgbImage::from_pixel(90, 90, image::Rgb([200, 0, 0])).save(&archivo).unwrap();
        for (tamano, izquierda, derecha) in [((400, 100), (5, 50), (395, 50)), ((100, 400), (50, 5), (50, 395))] {
            let f = abrir_foto(&archivo, tamano).unwrap();
            let clara = |lado, (x, y)| f.en(lado).get_pixel(x, y)[0] > 150; // el fondo va a media luz
            assert!(clara(0.0, izquierda) && !clara(0.0, derecha));
            assert!(!clara(1.0, izquierda) && clara(1.0, derecha));
            assert!(clara(0.5, (tamano.0 / 2, tamano.1 / 2)) && !clara(0.5, izquierda) && !clara(0.5, derecha));
        }
        assert_eq!(abrir_foto(&archivo, (100, 100)).unwrap().sobra(), (0, 0));
        std::fs::remove_file(archivo).unwrap();
    }

    #[test]
    fn que_es_un_pase() {
        assert_eq!(juntar(&fotos("C:/a.JPG|C:/b.png").unwrap()), "C:/a.JPG|C:/b.png");
        assert!(fotos("C:/a.jpg|C:/b.mp4").is_none() && fotos("C:/b.gif").is_none() && fotos("C:/a.jpg|C:/b.GIF").is_some() && fotos("").is_none());
    }

    /// Fotos HEIC de verdad: FOTOS=carpeta SALIDA=carpeta cargo test fotos_heic -- --ignored --nocapture
    #[test]
    #[ignore]
    fn fotos_heic() {
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
        for a in std::fs::read_dir(std::env::var("FOTOS").unwrap()).unwrap().flatten().map(|a| a.path()).filter(|a| es_foto(a)) {
            let t = std::time::Instant::now();
            let nombre = a.file_name().unwrap().to_string_lossy();
            match leer_foto(&a) {
                Ok(i) => {
                    println!("{nombre}: {}x{} en {:?}", i.width(), i.height(), t.elapsed());
                    i.thumbnail(500, 500).to_rgb8().save(Path::new(&std::env::var("SALIDA").unwrap()).join(format!("{nombre}.png"))).unwrap();
                }
                Err(e) => println!("{e}"),
            }
        }
    }

    #[test]
    fn nombres() {
        assert_eq!(nombre_seguro(Path::new("C:/v/Mi vídeo/año 1.mkv")), "a_o_1");
        assert_eq!(nombre_seguro(Path::new("")), "video");
        assert_eq!(nombre_seguro(Path::new(&"a".repeat(99))).len(), 40);
    }
}
