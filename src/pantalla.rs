// SPDX-License-Identifier: GPL-3.0-or-later
//! Protocolo de la TURZX de 8,8" por USB, tomado de turing-smart-screen-python (GPL-3.0-or-later).
use crate::idioma::tr;
use crate::trf;
use image::{ImageBuffer, Pixel, Rgb, RgbImage, Rgba};
use serialport::{ClearBuffer, FlowControl, SerialPort, SerialPortType};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const ANCHO: u32 = 1920;
pub const ALTO: u32 = 480;
pub const MAX_PARCIAL: u32 = 3_000_000; // bytes; con zonas mayores la pantalla (rom1.90) se atasca

pub const FONDO: Rgb<u8> = Rgb([11, 13, 18]);
const MAX_RESPUESTA: usize = 10240; // la lista de archivos; las demás son más cortas

/// RGB, o RGBA si lleva su propia transparencia para ir sobre un vídeo.
pub type Imagen<P> = ImageBuffer<P, Vec<u8>>;
/// Rectángulo que cambia: x0, y0, x1, y1.
pub type Zona = (u32, u32, u32, u32);

/// Rectángulo que cambia entre dos imágenes dentro de las columnas x0..x1.
pub fn cambios<P: Pixel<Subpixel = u8> + PartialEq>(antes: &Imagen<P>, ahora: &Imagen<P>, (x0, x1): (u32, u32)) -> Option<Zona> {
    let mut zona: Option<Zona> = None;
    for y in 0..ALTO {
        for x in x0..x1 {
            if antes.get_pixel(x, y) != ahora.get_pixel(x, y) {
                let (a, b, c, _) = zona.unwrap_or((x, y, x + 1, y + 1));
                zona = Some((a.min(x), b, c.max(x + 1), y + 1));
            }
        }
    }
    zona
}

fn rellenar(mut datos: Vec<u8>, relleno: u8) -> Vec<u8> {
    datos.resize(datos.len().next_multiple_of(250), relleno);
    datos
}

fn trocear(datos: &[u8]) -> Vec<u8> {
    datos.chunks(249).collect::<Vec<_>>().join(&0)
}

/// Lo que se ve encima de un vídeo.
#[derive(Clone, Default, PartialEq)]
pub struct Encima {
    pub zonas: Vec<Zona>,
    /// Sin transparencia: la carátula.
    pub opaca: Zona,
}

fn dentro(z: &Zona, x: u32, y: u32) -> bool {
    (z.0..z.2).contains(&x) && (z.1..z.3).contains(&y)
}

/// Columna x de la imagen, de abajo arriba: es una fila de la pantalla, vertical por dentro.
fn columna<P: Pixel<Subpixel = u8>>(img: &Imagen<P>, x: u32, y0: u32, y1: u32, canales: usize, encima: Option<&Encima>, salida: &mut Vec<u8>) {
    for y in (y0..y1).rev() {
        let Rgba([r, g, b, propia]) = img.get_pixel(x, y).to_rgba();
        let a = match encima {
            _ if P::CHANNEL_COUNT == 4 => propia,
            None => 255,
            Some(e) if dentro(&e.opaca, x, y) => 255,
            Some(e) if e.zonas.iter().any(|z| dentro(z, x, y)) => opacidad(&Rgb([r, g, b])),
            Some(_) => 0,
        };
        salida.extend_from_slice(&[b, g, r, a][..canales]);
    }
}

/// Opacidad sobre un vídeo: fondo a medias y texto opaco con el borde suave.
pub fn opacidad(p: &Rgb<u8>) -> u8 {
    let lejos = (0..3).map(|i| p[i].abs_diff(FONDO[i])).max().unwrap_or(0);
    136 + lejos.min(119)
}

/// Principio y largo de la columna x entre y0 e y1, en la orientación interna.
fn tramo(x: u32, y0: u32, y1: u32) -> [u8; 5] {
    let [_, a, b, c] = (x * ALTO + ALTO - y1).to_be_bytes();
    let [d, e] = ((y1 - y0) as u16).to_be_bytes();
    [a, b, c, d, e]
}

fn paquete_parcial<P: Pixel<Subpixel = u8>>(img: &Imagen<P>, (x0, y0, x1, y1): Zona, canales: usize, encima: Option<&Encima>) -> Vec<u8> {
    let mut datos = Vec::new();
    for x in x0..x1 {
        datos.extend_from_slice(&tramo(x, y0, y1));
        columna(img, x, y0, y1, canales, encima, &mut datos);
    }
    datos
}

/// Orden sobre un archivo o carpeta de la pantalla.
fn orden_ruta(op: u8, ruta: &str) -> Vec<u8> {
    let mut orden = vec![op, 0xef, 0x69, 0];
    orden.extend_from_slice(&(ruta.len() as u32).to_be_bytes()[1..]);
    orden.extend_from_slice(&[0; 3]);
    orden.extend_from_slice(ruta.as_bytes());
    orden
}

/// Carpeta de vídeos y KB libres. La respuesta es total-usado-libre de la memoria interna y luego de la SD.
/// Sin tarjeta, /mnt/SDCARD es una carpeta de la partición del sistema, donde solo cabe 1,4 MB.
fn carpeta(espacio: &str) -> Option<(&'static str, u64)> {
    let n: Vec<u64> = espacio.split('-').filter_map(|v| v.trim().parse().ok()).collect();
    match n[..] {
        [_, _, _, sd, _, libre] if sd > 0 => Some(("/mnt/SDCARD/video/", libre)),
        [_, _, libre, ..] => Some(("/mnt/UDISK/video/", libre)),
        _ => None,
    }
}

/// Nombres de archivo de una respuesta "result:dir:a/b/file:uno.mp4/dos.mp4/".
fn archivos(lista: &str) -> Vec<String> {
    let nombres = lista.split_once("file:").map_or("", |(_, n)| n);
    // shortcut: la respuesta es de 10 KB, así que con cientos de vídeos la lista sale cortada (y el último
    // nombre, sin "/" detrás, se descarta); leer más bloques si llega a pasar
    nombres.split_inclusive('/').filter_map(|n| n.strip_suffix('/')).filter(|n| !n.is_empty()).map(String::from).collect()
}

pub struct Pantalla {
    puerto: Box<dyn SerialPort>,
    canales: usize,
    n: u32,
    /// Con un vídeo en marcha, lo que se dibuja va encima y solo se ve esto.
    pub encima: Option<Encima>,
    /// El último que se mandó, en %; None = no se sabe cuál tiene.
    brillo: Option<u8>,
}

fn abrir(nombre: &str) -> serialport::Result<Box<dyn SerialPort>> {
    serialport::new(nombre, 115200)
        .flow_control(FlowControl::Hardware)
        .dtr_on_open(true)
        .timeout(Duration::from_secs(1))
        .open()
}

fn buscar() -> io::Result<String> {
    for _ in 0..15 {
        let mut dormida = None;
        for p in serialport::available_ports()? {
            if let SerialPortType::UsbPort(usb) = p.port_type {
                if (usb.vid, usb.pid) == (0x0525, 0xA4A7) {
                    return Ok(p.port_name);
                }
                if usb.serial_number.as_deref() == Some("CT88INCH") {
                    dormida = Some(p.port_name);
                }
            }
        }
        if let Some(nombre) = dormida {
            let _ = abrir(&nombre); // abrir este puerto la despierta
        }
        sleep(Duration::from_secs(1));
    }
    Err(io::Error::other(tr("No encuentro la pantalla. ¿Está conectada?", "Screen not found. Is it connected?")))
}

impl Pantalla {
    pub fn new() -> io::Result<Self> {
        let puerto = abrir(&buscar()?)?;
        puerto.clear(ClearBuffer::Input)?;
        let mut p = Pantalla { puerto, canales: 3, n: 0, encima: None, brillo: None };
        p.enviar(b"\x01\xef\x69\0\0\0\x01\0\0\0\xc5\xd3".to_vec(), 0)?;
        let id = String::from_utf8_lossy(&p.leer(23)?).trim_matches('\0').to_string();
        if !id.starts_with("chs_") {
            return Err(io::Error::other(trf!("La pantalla no respondió como se esperaba: {id:?}", "Unexpected answer from the screen: {id:?}")));
        }
        let rom = id.split('.').nth(2).and_then(|r| r.trim().parse().ok()).unwrap_or(87);
        p.canales = if (89..=100).contains(&rom) { 4 } else { 3 };
        p.enviar(b"\x79\xef\x69\0\0\0\x01".to_vec(), 0)?; // parar vídeo
        p.enviar(b"\x96\xef\x69\0\0\0\x01".to_vec(), 0)?; // parar el resto
        p.leer(1024)?;
        p.voltear(false)?;
        Ok(p)
    }

    /// Apaga la pantalla: encendida se cuelga al suspenderse el PC, aunque nadie le hable. La despierta buscar().
    pub fn apagar(mut self) {
        let _ = self.enviar(b"\x79\xef\x69\0\0\0\x01".to_vec(), 0);
        let _ = self.enviar(b"\x96\xef\x69\0\0\0\x01".to_vec(), 0);
        let _ = self.leer(1024);
        let _ = self.enviar(b"\x83\xef\x69\0\0\0\x01".to_vec(), 0);
        let _ = self.puerto.flush();
    }

    fn enviar(&mut self, datos: Vec<u8>, relleno: u8) -> io::Result<()> {
        self.puerto.set_timeout(Duration::from_secs(5))?;
        self.puerto.write_all(&rellenar(datos, relleno))
    }

    /// Lee hasta n bytes. Espera 1 s a que empiecen a llegar y acaba tras 100 ms de silencio.
    fn leer(&mut self, n: usize) -> io::Result<Vec<u8>> {
        let limite = Instant::now() + Duration::from_secs(1);
        let (mut datos, mut trozo) = (Vec::new(), [0; 1024]);
        while datos.len() < n {
            let mut queda = limite.saturating_duration_since(Instant::now());
            if !datos.is_empty() {
                queda = queda.min(Duration::from_millis(100));
            }
            if queda < Duration::from_millis(1) {
                break;
            }
            self.puerto.set_timeout(queda)?;
            match self.puerto.read(&mut trozo[..(n - datos.len()).min(1024)]) {
                Ok(k) => datos.extend_from_slice(&trozo[..k]),
                Err(e) if e.kind() == io::ErrorKind::TimedOut => break,
                Err(e) => return Err(e),
            }
        }
        Ok(datos)
    }

    fn estado(&mut self) -> io::Result<Vec<u8>> {
        self.enviar(b"\xcf\xef\x69\0\0\0\x01".to_vec(), 0)?;
        self.leer(1024)
    }

    /// Manda una orden y devuelve su respuesta en texto.
    fn preguntar(&mut self, orden: Vec<u8>) -> io::Result<String> {
        let mut r = Vec::new();
        for _ in 0..2 {
            // a veces ignora la primera orden después de conectar
            self.puerto.clear(ClearBuffer::Input)?;
            self.enviar(orden.clone(), 0)?;
            r = self.leer(MAX_RESPUESTA)?;
            if !r.is_empty() {
                break;
            }
        }
        Ok(String::from_utf8_lossy(&r).replace('\0', ""))
    }

    fn espacio(&mut self) -> io::Result<(&'static str, u64)> {
        let r = self.preguntar(b"\x64\xef\x69\0\0\0\x01".to_vec())?;
        carpeta(&r).ok_or_else(|| io::Error::other(trf!("La pantalla no dice su espacio: {r:?}", "The screen does not report its free space: {r:?}")))
    }

    /// Rutas de los vídeos guardados en la SD o, si no hay, en la memoria interna.
    pub fn videos(&mut self) -> io::Result<Vec<String>> {
        let (carpeta, _) = self.espacio()?;
        let lista = self.preguntar(orden_ruta(0x65, carpeta))?;
        Ok(archivos(&lista).into_iter().map(|n| format!("{carpeta}{n}")).collect())
    }

    /// Bytes de un archivo; 0 si no existe.
    pub fn tamano(&mut self, ruta: &str) -> io::Result<u64> {
        let r = self.preguntar(orden_ruta(0x6e, ruta))?;
        r.trim().parse().map_err(|_| io::Error::other(trf!("Respuesta inesperada de la pantalla: {r:?}", "Unexpected answer from the screen: {r:?}")))
    }

    /// En %; con 0 se apaga la luz. None = dejar el que tenga, salvo que esté apagada.
    pub fn brillo(&mut self, nivel: Option<u8>) -> io::Result<()> {
        let nivel = nivel.or(self.brillo.filter(|b| *b == 0).map(|_| 100));
        if nivel.is_some() && nivel != self.brillo {
            let valor = (nivel.unwrap_or(100) as u32 * 255 / 100) as u8;
            self.enviar([b"\x7b\xef\x69\0\0\0\x01\0\0\0".as_slice(), &[valor]].concat(), 0)?;
            self.brillo = nivel;
        }
        Ok(())
    }

    /// Media vuelta a los vídeos; a las imágenes no les afecta.
    fn voltear(&mut self, si: bool) -> io::Result<()> {
        self.brillo = None; // esta orden puede cambiarlo
        self.enviar([b"\x7d\xef\x69\0\0\0\x05\0\0\0\x2d\0\0".as_slice(), &[si as u8, 0]].concat(), 0)
    }

    /// La pantalla lo repite sola hasta que se abre otra conexión. Error NotFound si no está.
    pub fn reproducir(&mut self, ruta: &str, del_reves: bool) -> io::Result<()> {
        // dice que sí aunque el archivo no exista
        if self.tamano(ruta)? == 0 {
            return Err(io::Error::new(io::ErrorKind::NotFound, tr("El vídeo ya no está en la pantalla", "The video is no longer on the screen")));
        }
        self.voltear(del_reves)?;
        let r = self.preguntar(orden_ruta(0x78, ruta))?;
        if !r.contains("play_video_success") {
            return Err(io::Error::other(trf!("No se reproduce: {r:?}", "It does not play: {r:?}")));
        }
        self.voltear(del_reves)?; // comprobado así, antes y después de empezar
        self.encima = Some(Encima::default());
        Ok(())
    }

    /// Fotogramas dibujados desde que empezó el vídeo.
    pub fn fotogramas(&mut self) -> io::Result<u64> {
        let r = self.preguntar(b"\xcf\xef\x69\0\0\0\x01".to_vec())?;
        let n = r.split_once("renderCnt:").and_then(|(_, n)| n.trim().parse().ok());
        n.ok_or_else(|| io::Error::other(trf!("La pantalla no responde: {r:?}", "The screen does not answer: {r:?}")))
    }

    /// Guarda un vídeo ya convertido y devuelve su ruta. Nunca pisa otro distinto con el mismo nombre.
    /// `avance` recibe la parte subida, de 0 a 1. Si se cancela, error Interrupted y no queda nada en la pantalla.
    pub fn subir(&mut self, archivo: &Path, nombre: &str, cancelar: &AtomicBool, mut avance: impl FnMut(f64)) -> io::Result<String> {
        let mut origen = File::open(archivo)?;
        let bytes = origen.metadata()?.len();
        let (carpeta, libre) = self.espacio()?;
        let mut ruta = format!("{carpeta}{nombre}.mp4");
        for i in 2.. {
            match self.tamano(&ruta)? {
                0 => break,
                n if n == bytes => return Ok(ruta), // ya estaba
                _ => ruta = format!("{carpeta}{nombre}-{i}.mp4"),
            }
        }
        let corto = u32::try_from(bytes).ok().filter(|_| bytes / 1024 + 1024 < libre);
        let no_cabe = || io::Error::new(io::ErrorKind::StorageFull, trf!("No cabe: ocupa {} MB", "Not enough space: it needs {} MB", bytes / 1_000_000));
        let corto = corto.ok_or_else(no_cabe)?;
        if cancelar.load(Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut orden = orden_ruta(0x6f, &ruta);
        orden.extend_from_slice(&corto.to_le_bytes());
        let r = self.preguntar(orden)?;
        if !r.contains("create_success") {
            return Err(io::Error::other(trf!("La pantalla no acepta el vídeo: {r:?}", "The screen does not accept the video: {r:?}")));
        }
        let mut avisos = Vec::new(); // "transporting" cada cierto tiempo y "file_rev_done" al acabar
        let mut trozo = vec![0; 249 * 128];
        let mut subidos = 0;
        loop {
            if cancelar.load(Relaxed) {
                return Err(self.dejar_a_medias(&ruta).err().unwrap_or(io::ErrorKind::Interrupted.into()));
            }
            let mut n = 0;
            while n < trozo.len() {
                match origen.read(&mut trozo[n..])? {
                    0 => break,
                    k => n += k,
                }
            }
            if n == 0 {
                break;
            }
            self.enviar(trocear(&trozo[..n]), 0)?;
            subidos += n as u64;
            avance(subidos as f64 / bytes as f64);
            let hay = self.puerto.bytes_to_read()? as usize;
            avisos.extend(self.leer(hay)?);
        }
        let limite = Instant::now() + Duration::from_secs(30);
        let acabo = |avisos: &[u8]| String::from_utf8_lossy(avisos).replace('\0', "").contains("file_rev_done");
        while !acabo(&avisos) && Instant::now() < limite {
            avisos.extend(self.leer(1024)?);
        }
        sleep(Duration::from_millis(500)); // todavía manda algún aviso más
        if self.tamano(&ruta)? != bytes {
            self.borrar(&ruta)?;
            return Err(io::Error::other(tr("El vídeo no se guardó entero en la pantalla", "The video was not fully saved on the screen")));
        }
        Ok(ruta)
    }

    /// Borra lo que se haya subido. Hasta pasados 6 s sin recibir nada, la pantalla toma cualquier orden por parte del archivo.
    fn dejar_a_medias(&mut self, ruta: &str) -> io::Result<()> {
        let mut intento = || {
            sleep(Duration::from_millis(6500));
            self.borrar(ruta)
        };
        intento().or_else(|_| intento())
    }

    pub fn borrar(&mut self, ruta: &str) -> io::Result<()> {
        self.enviar(orden_ruta(0x66, ruta), 0)?; // no contesta
        if self.tamano(ruta)? != 0 {
            return Err(io::Error::other(tr("La pantalla no ha borrado el vídeo", "The screen did not delete the video")));
        }
        Ok(())
    }

    pub fn completa<P: Pixel<Subpixel = u8>>(&mut self, img: &Imagen<P>) -> io::Result<()> {
        let mut bgra = Vec::with_capacity((ANCHO * ALTO * 4) as usize);
        for x in 0..ANCHO {
            columna(img, x, 0, ALTO, 4, self.encima.as_ref(), &mut bgra);
        }
        self.enviar(b"\x86\xef\x69\0\0\0\x01".to_vec(), 0)?;
        self.enviar(vec![0x2c], 0x2c)?;
        let mut orden = b"\xc8\xef\x69\0\x38\x40".to_vec();
        orden.extend_from_slice(&((ALTO * ALTO / 64) as u16).to_be_bytes());
        self.enviar(orden, 0)?;
        self.enviar(trocear(&bgra), 0)?;
        self.leer(1024)?;
        self.n = 0; // la pantalla reinicia su contador con cada imagen completa
        self.estado()?;
        Ok(())
    }

    pub fn mostrar(&mut self, img: &RgbImage, zona: Zona) -> io::Result<()> {
        let (x0, y0, x1, y1) = zona;
        if (x1 - x0) * (y1 - y0) * self.canales as u32 > MAX_PARCIAL {
            return self.completa(img);
        }
        self.parcial(img, zona).map(drop)
    }

    /// La zona no debe pasar de MAX_PARCIAL. Devuelve false si hubo que repetir con la imagen completa.
    pub fn parcial<P: Pixel<Subpixel = u8>>(&mut self, img: &Imagen<P>, zona: Zona) -> io::Result<bool> {
        let mut datos = paquete_parcial(img, zona, self.canales, self.encima.as_ref());
        let mut orden = b"\xcc\xef\x69\0".to_vec();
        orden.extend_from_slice(&(datos.len() as u32 + 2).to_be_bytes()[1..]);
        orden.extend_from_slice(&[0; 3]);
        orden.extend_from_slice(&self.n.to_be_bytes());
        self.enviar(orden, 0)?;
        // la marca final va antes de trocear: partida entre dos paquetes, la pantalla pierde el hilo
        datos.extend_from_slice(b"\xef\x69");
        self.enviar(trocear(&datos), 0)?;
        self.n += 1;
        let bien = self.estado()?.windows(12).any(|v| v == b"needReSend:0");
        if !bien {
            self.completa(img)?;
        }
        Ok(bien)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suma(datos: &[u8]) -> u64 {
        datos.iter().fold(0, |s, &b| (s * 31 + b as u64) % 1_000_000_007)
    }

    /// Los valores salen de espejo.py con la misma imagen.
    #[test]
    fn igual_que_python() {
        let img = RgbImage::from_fn(ANCHO, ALTO, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x * 7 + y * 3) % 256) as u8])
        });
        for (canales, esperado) in [(3, PY3), (4, PY4)] {
            let datos = paquete_parcial(&img, (1400, 33, 1700, 470), canales, None);
            let envio = rellenar(trocear(&datos), 0);
            assert_eq!((envio.len(), suma(&envio)), esperado);
        }
    }

    #[test]
    fn zona_que_cambia() {
        let a = RgbImage::new(ANCHO, ALTO);
        let mut b = a.clone();
        b.put_pixel(700, 90, image::Rgb([1, 2, 3]));
        b.put_pixel(650, 95, image::Rgb([1, 2, 3]));
        assert_eq!(cambios(&a, &b, (540, 1400)), Some((650, 90, 701, 96)));
        assert_eq!(cambios(&a, &b, (0, 540)), None);
    }

    #[test]
    fn datos_sobre_video() {
        let mut img = RgbImage::from_pixel(ANCHO, ALTO, FONDO);
        img.put_pixel(1500, 100, Rgb([240, 242, 246]));
        // de abajo arriba: fondo a medias y texto opaco
        let encima = Encima { zonas: vec![(1500, 0, 1501, 480)], ..Default::default() };
        let datos = paquete_parcial(&img, (1500, 100, 1501, 102), 4, Some(&encima));
        assert_eq!(datos[5..], [18, 13, 11, 136, 246, 242, 240, 255]);
        let fuera = paquete_parcial(&img, (960, 100, 961, 101), 4, Some(&encima));
        assert_eq!(fuera[8], 0); // deja ver el vídeo
        let caratula = Encima { opaca: (960, 0, 961, 480), ..encima };
        assert_eq!(paquete_parcial(&img, (960, 100, 961, 101), 4, Some(&caratula))[8], 255);
    }

    /// Con la pantalla conectada, el panel parado y algún vídeo guardado.
    #[test]
    #[ignore]
    fn encima_de_un_video() {
        let mut p = Pantalla::new().unwrap();
        let ruta = p.videos().unwrap().remove(0);
        p.reproducir(&ruta, true).unwrap();
        sleep(Duration::from_secs(1));
        let (cuadros, t0) = (p.fotogramas().unwrap(), Instant::now());
        sleep(Duration::from_secs(4));
        let solo = (p.fotogramas().unwrap() - cuadros) as f64 / t0.elapsed().as_secs_f64();
        p.encima = Some(Encima { zonas: vec![(5, 70, 535, 410), (1430, 20, 1890, 440)], ..Default::default() });
        let mut img = RgbImage::from_pixel(ANCHO, ALTO, FONDO);
        p.completa(&img).unwrap();
        let (cuadros, t0) = (p.fotogramas().unwrap(), Instant::now());
        for i in 1..=16 {
            let antes = img.clone();
            // al ritmo del panel, con zonas tan grandes como los recuadros
            image::imageops::replace(&mut img, &RgbImage::from_pixel(i * 30, i * 20, Rgb([255, 15 * i as u8, 0])), 20, 80);
            image::imageops::replace(&mut img, &RgbImage::from_pixel(i * 28, i * 25, Rgb([0, 15 * i as u8, 255])), 1440, 30);
            for x in [(5, 535), (1430, 1890)] {
                let zona = cambios(&antes, &img, x).unwrap();
                assert!(p.parcial(&img, zona).unwrap(), "la pantalla pidió repetir");
            }
            sleep(Duration::from_millis(500));
        }
        let fps = (p.fotogramas().unwrap() - cuadros) as f64 / t0.elapsed().as_secs_f64();
        println!("solo a {solo:.1} fps, con datos a {fps:.1} fps");
        assert!(fps > solo * 0.95);
        // el dibujo animado del tiempo: poco, pero seguido
        let (cuadros, t0, mut n) = (p.fotogramas().unwrap(), Instant::now(), 0);
        while t0.elapsed() < Duration::from_secs(8) {
            n += 1;
            image::imageops::replace(&mut img, &RgbImage::from_pixel(100, 100, Rgb([255, (n * 40 % 256) as u8, 60])), 300, 200);
            assert!(p.parcial(&img, (300, 200, 400, 300)).unwrap(), "la pantalla pidió repetir");
            sleep(Duration::from_millis(40));
        }
        let fps = (p.fotogramas().unwrap() - cuadros) as f64 / t0.elapsed().as_secs_f64();
        println!("animación a {:.1} por segundo, vídeo a {fps:.1} fps", n as f64 / 8.0);
        assert!(fps > solo * 0.95);
    }

    #[test]
    fn almacenamiento() {
        assert_eq!(carpeta("68024-2452-62084-0-0-0"), Some(("/mnt/UDISK/video/", 62084)));
        assert_eq!(carpeta("68024-2452-62084-31146496-82000-31064496"), Some(("/mnt/SDCARD/video/", 31064496)));
        assert_eq!(carpeta(""), None);
        assert_eq!(archivos("result:dir:img/file:A.mp4.mp4/b c.mp4/cort"), ["A.mp4.mp4", "b c.mp4"]);
        assert!(archivos("result:dir:file:").is_empty());
        assert_eq!(orden_ruta(0x78, "/a"), b"\x78\xef\x69\0\0\0\x02\0\0\0/a");
    }

    /// Con la pantalla conectada y el panel parado. Convierte, sube, reproduce y borra un vídeo de prueba.
    #[test]
    #[ignore]
    fn video_completo() {
        let (origen, listo) = (std::env::temp_dir().join("turzx-o.gif"), std::env::temp_dir().join("turzx-c.mp4"));
        let cuadros = (0..40).map(|i| image::Frame::new(image::RgbaImage::from_fn(320, 180, |x, y| {
            image::Rgba([(x + i * 8) as u8, y as u8, (x ^ y) as u8, 255])
        })));
        image::codecs::gif::GifEncoder::new(File::create(&origen).unwrap()).encode_frames(cuadros).unwrap();
        crate::video::convertir(&origen, &listo, 0.5, 0, &false.into(), |_| ()).unwrap();
        let mut p = Pantalla::new().unwrap();
        let antes = p.videos().unwrap();
        let ruta = p.subir(&listo, "prueba-automatica", &false.into(), |_| ()).unwrap();
        assert_eq!(p.subir(&listo, "prueba-automatica", &false.into(), |_| ()).unwrap(), ruta); // no lo repite
        std::fs::write(&listo, [0; 5000]).unwrap();
        let otra = p.subir(&listo, "prueba-automatica", &false.into(), |_| ()).unwrap();
        assert_ne!(otra, ruta); // distinto con el mismo nombre: no lo pisa
        assert_eq!(p.videos().unwrap().len(), antes.len() + 2);
        // cancelar a mitad no deja nada, y la pantalla sigue respondiendo
        std::fs::write(&listo, vec![0; 8_000_000]).unwrap();
        let (t, parar) = (Instant::now(), AtomicBool::new(false));
        let e = p.subir(&listo, "prueba-cancelada", &parar, |parte| parar.store(parte > 0.3, Relaxed)).unwrap_err();
        println!("cancelar tarda {:?}", t.elapsed());
        assert_eq!((e.kind(), p.videos().unwrap().len()), (io::ErrorKind::Interrupted, antes.len() + 2));
        p.reproducir(&ruta, false).unwrap();
        sleep(Duration::from_secs(2));
        let a = p.fotogramas().unwrap();
        sleep(Duration::from_secs(2));
        let b = p.fotogramas().unwrap();
        println!("fotogramas en 2 s: {}", b - a);
        assert!(b - a > 50);
        drop(p);
        let mut p = Pantalla::new().unwrap();
        p.borrar(&ruta).unwrap();
        p.borrar(&otra).unwrap();
        assert_eq!(p.videos().unwrap(), antes);
        assert_eq!(p.reproducir(&ruta, false).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    /// Con la pantalla conectada y el panel parado: cargo test --release -- --ignored --nocapture
    /// Envía zonas de muchos tamaños; en las críticas la marca final cae en el límite de un paquete.
    #[test]
    #[ignore]
    fn zonas_de_todos_los_tamanos() {
        let mut p = Pantalla::new().unwrap();
        let mut img = RgbImage::from_pixel(ANCHO, ALTO, image::Rgb([0, 40, 90]));
        p.completa(&img).unwrap();
        let (mut azar, mut fallos) = (12345u32, [0; 2]);
        let mut sortear = |n: u32| {
            azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (azar >> 16) % n
        };
        for critica in [false, true] {
            for _ in 0..150 {
                let (x0, y0, w, h) = loop {
                    let (w, h) = (20 + sortear(840), 20 + sortear(460));
                    let resto = w as usize * (h as usize * p.canales + 5) % 249;
                    if critica == (resto == 0 || resto == 248) {
                        break (sortear(ANCHO - w), sortear(ALTO - h), w, h);
                    }
                };
                let color = image::Rgb([sortear(256) as u8, sortear(256) as u8, sortear(256) as u8]);
                image::imageops::replace(&mut img, &RgbImage::from_pixel(w, h, color), x0 as i64, y0 as i64);
                let bien = p.parcial(&img, (x0, y0, x0 + w, y0 + h)).unwrap();
                fallos[critica as usize] += !bien as u32;
            }
        }
        println!("fallos normales y críticas: {fallos:?}");
        assert_eq!(fallos, [0, 0]);
    }

    const PY3: (usize, u64) = (396500, 243776472);
    const PY4: (usize, u64) = (528250, 305728249);
}
