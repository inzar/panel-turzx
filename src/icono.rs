// SPDX-License-Identifier: GPL-3.0-or-later
//! Icono junto al reloj de Windows, con un menú para elegir qué sale en la pantalla.
use crate::diseno::{self, Diseno};
use crate::recorte::{self, Eleccion};
use crate::{ajustes, tema};
use panel_turzx::idioma::tr;
use panel_turzx::trf;
use panel_turzx::ventana::ventanas;
use panel_turzx::video::{ENTRE_FOTOS, convertir, convertir_fotos, es_foto, fotos, juntar, nombre_seguro};
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification};
use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPEN_FILENAME_FLAGS, OPENFILENAMEW};
use windows::Win32::UI::Shell::{StrCmpLogicalW,
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

pub enum Pedido {
    Panel,
    /// Ruta de un vídeo en la pantalla, o nombre de un tema.
    Ver(String),
    /// Copiar en la pantalla esta ventana del PC (su HWND) hasta que se cierre.
    Clonar(isize),
    /// Poner o quitar la información sobre el vídeo.
    Datos,
    /// Los datos del PC que se ven.
    Medidas(u64),
    /// Ruta en la pantalla.
    Borrar(String),
    /// Se ha cambiado la postura o los recuadros de este vídeo, o del panel (diseno::PANEL).
    Colocado(String),
    /// Archivo ya convertido, que se borra al subirlo, su nombre y lo que se eligió para él.
    Subir(PathBuf, String, Eleccion),
}

/// Lo que muestra el menú; lo actualiza el hilo del panel.
pub struct Estado {
    /// Rutas de los vídeos guardados en la pantalla.
    pub videos: Vec<String>,
    /// El que se está viendo; None = el panel.
    pub actual: Option<String>,
}

pub static ESTADO: Mutex<Estado> = Mutex::new(Estado { videos: Vec::new(), actual: None });
/// La ventana que se está copiando; 0 = ninguna.
pub static CLONADA: AtomicIsize = AtomicIsize::new(0);
/// Las del último menú abierto, en el mismo orden.
static ABIERTAS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// Si se ven la información sobre el vídeo.
pub static DATOS: AtomicBool = AtomicBool::new(true);
static PEDIDOS: OnceLock<Sender<Pedido>> = OnceLock::new();
/// Lo que se está haciendo con el vídeo que se añade, para el menú y el texto del icono.
static PROGRESO: Mutex<String> = Mutex::new(String::new());
/// Se está convirtiendo o subiendo algo, y se puede cancelar.
static CONVIRTIENDO: AtomicBool = AtomicBool::new(false);
pub static CANCELAR: AtomicBool = AtomicBool::new(false);
static ANADIENDO: AtomicBool = AtomicBool::new(false);
static VENTANA: AtomicIsize = AtomicIsize::new(0);
pub static SALIR: AtomicBool = AtomicBool::new(false);
static BARRA_CREADA: AtomicU32 = AtomicU32::new(0);

const AVISO: u32 = WM_APP + 1;
const PANEL: usize = 1;
const CERRAR: usize = 2;
const ANADIR: usize = 3;
const AJUSTES: usize = 4;
const PARAR: usize = 5;
const PRIMERO: usize = 100;
const TEMAS: usize = 10_000;
const VENTANAS: usize = 20_000;

/// Una pantalla ancha con tres barras.
fn dibujo() -> Result<HICON> {
    let mut bgra = [0u8; 32 * 32 * 4];
    for (i, p) in bgra.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 32, i / 32);
        if (6..26).contains(&y) {
            let barra = (4..28).contains(&x) && [(10, 24), (15, 14), (20, 19)].iter().any(|&(b, n)| (b..b + 3).contains(&y) && x < 4 + n);
            p.copy_from_slice(if barra { &[18, 13, 11, 255] } else { &[170, 196, 64, 255] });
        }
    }
    unsafe { CreateIcon(None, 32, 32, 1, 32, [0u8; 128].as_ptr(), bgra.as_ptr()) }
}

/// El PC se está suspendiendo; hasta que vuelva no se toca la pantalla.
pub static DORMIDO: AtomicBool = AtomicBool::new(false);
/// El hilo del panel ya la ha soltado.
pub static SUELTA: AtomicBool = AtomicBool::new(false);
/// Intentos seguidos sin respuesta de la pantalla.
pub static FALLOS: AtomicU32 = AtomicU32::new(0);
pub const MUCHOS_FALLOS: u32 = 3;

pub fn no_responde() -> &'static str {
    tr("La pantalla no responde. Desenchúfala y vuelve a enchufarla.", "The screen is not responding. Unplug it and plug it back in.")
}

/// Windows se suspende o vuelve. Al suspender espera a que la pantalla reciba la orden de apagarse; Windows da 2 s.
unsafe extern "system" fn energia(_: *const c_void, que: u32, _: *const c_void) -> u32 {
    match que {
        PBT_APMSUSPEND => {
            SUELTA.store(false, Relaxed);
            DORMIDO.store(true, Relaxed);
            // shortcut: a mitad de subir un vídeo no da tiempo a apagarla; cortar la subida si llega a pasar
            for _ in 0..36 {
                if SUELTA.load(Relaxed) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => DORMIDO.store(false, Relaxed),
        _ => {}
    }
    0
}

fn programa_nombre() -> &'static str {
    tr("Pantalla TURZX", "TURZX screen")
}

fn datos(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

/// Deja siempre el cero final.
fn copiar(destino: &mut [u16], texto: &str) {
    let hueco = destino.len() - 1;
    for (a, b) in destino[..hueco].iter_mut().zip(texto.encode_utf16()) {
        *a = b;
    }
}

/// Notificación de Windows.
pub fn avisar(texto: &str) {
    let mut d = datos(HWND(VENTANA.load(Relaxed) as _));
    d.uFlags = NIF_INFO;
    copiar(&mut d.szInfoTitle, programa_nombre());
    copiar(&mut d.szInfo, texto);
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

/// Texto que sale al dejar el ratón sobre el icono.
fn rotular(texto: &str) {
    let mut d = datos(HWND(VENTANA.load(Relaxed) as _));
    d.uFlags = NIF_TIP;
    copiar(&mut d.szTip, texto);
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

/// Enseña el porcentaje en el menú y en el texto del icono. `parte` va de 0 a 1.
pub fn progreso(fase: &str, parte: f64) {
    if CANCELAR.load(Relaxed) {
        return; // que se quede en «Cancelando…»
    }
    let texto = format!("{fase}: {:.0} %", (parte * 100.0).floor());
    let mut p = PROGRESO.lock().unwrap();
    if *p != texto {
        rotular(&texto);
        *p = texto;
    }
}

pub fn pedir(p: Pedido) {
    if let Some(cola) = PEDIDOS.get() {
        let _ = cola.send(p); // solo falla si el hilo del panel ya acabó
    }
}

/// Pide un vídeo del PC, o una o varias fotos.
fn escoger(hwnd: HWND, titulo: &str) -> Option<String> {
    let tipos = "*.mp4;*.mkv;*.mov;*.avi;*.webm;*.wmv;*.m4v;*.gif;*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.heic;*.heif";
    let elegidos = pedir_archivos(hwnd, titulo, tr("Vídeos y fotos", "Videos and photos"), tipos, OFN_ALLOWMULTISELECT);
    let origen = juntar(&elegidos);
    if elegidos.len() > 1 && fotos(&origen).is_none() {
        avisar(tr("Elige un solo vídeo, o varias fotos.", "Choose a single video, or several photos."));
        return None;
    }
    Some(origen).filter(|o| !o.is_empty())
}

/// Pide fotos para añadir a un pase.
pub fn escoger_fotos(hwnd: HWND) -> Vec<PathBuf> {
    let mut f = pedir_archivos(hwnd, tr("Fotos para el pase", "Photos for the slideshow"), tr("Fotos", "Photos"), "*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.heic;*.heif;*.gif", OFN_ALLOWMULTISELECT);
    f.retain(|p| es_foto(p)); // con «Todos los archivos» se puede elegir cualquier cosa
    f
}

/// Pide un tema del programa original y lo añade. Devuelve su nombre.
pub fn anadir_tema(hwnd: HWND) -> Option<String> {
    let archivo = pedir_archivos(hwnd, tr("Tema del programa original", "Theme from the original program"), tr("Temas", "Themes"), "*.turtheme", Default::default()).pop()?;
    let (texto, nombre) = match tema::anadir(&archivo) {
        Ok((nombre, None)) => return Some(nombre),
        Ok((nombre, Some(faltan))) => (trf!("Tema añadido. Aún no se verá igual que en el original; falta:\n\n{faltan}.", "Theme added. It will not look exactly like the original yet; missing:\n\n{faltan}."), Some(nombre)),
        Err(e) => (e.to_string(), None),
    };
    unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(texto), &HSTRING::from(programa_nombre()), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
    nombre
}

/// Borra la copia de un tema, si se confirma. El archivo del que salió no se toca.
pub fn borrar_tema(hwnd: HWND, nombre: &str) {
    let corto = tema::nombre_corto(nombre);
    let pregunta = HSTRING::from(trf!("¿Quitar el tema «{corto}» del programa?\n\nTu archivo original no se borra.", "Remove the theme “{corto}” from the program?\n\nYour original file is not deleted."));
    let r = unsafe { MessageBoxW(Some(hwnd), &pregunta, &HSTRING::from(programa_nombre()), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) };
    if r == IDYES {
        if ESTADO.lock().unwrap().actual.as_deref() == Some(nombre) {
            pedir(Pedido::Panel);
        }
        // también su vídeo de la pantalla; el nombre solo se sabe antes de borrar el tema
        if let Some(v) = tema::Tema::abrir(nombre).ok().and_then(|t| t.en_pantalla(nombre)) {
            pedir(Pedido::Borrar(v));
        }
        avisar_si(tema::borrar(nombre));
        avisar_si(diseno::guardar(nombre, None));
    }
}

/// Los archivos elegidos, por orden de nombre; ninguno si se cancela.
fn pedir_archivos(hwnd: HWND, titulo: &str, tipos: &str, cuales: &str, mas: OPEN_FILENAME_FLAGS) -> Vec<PathBuf> {
    let titulo = HSTRING::from(titulo);
    let filtro = HSTRING::from(format!("{tipos}\0{cuales}\0{}\0*.*\0", tr("Todos los archivos", "All files")));
    let mut ruta = vec![0u16; 1 << 18]; // caben miles de fotos
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtro.as_ptr()),
        lpstrFile: PWSTR(ruta.as_mut_ptr()),
        nMaxFile: ruta.len() as u32,
        lpstrTitle: PCWSTR(titulo.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | mas,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return Vec::new();
    }
    // uno: su ruta; varios: la carpeta y los nombres
    let mut partes = ruta.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy);
    let primera = PathBuf::from(partes.next().unwrap_or_default());
    let mut nombres: Vec<_> = partes.collect();
    if nombres.is_empty() {
        return vec![primera];
    }
    nombres.sort_by(|a, b| unsafe { StrCmpLogicalW(&HSTRING::from(a), &HSTRING::from(b)) }.cmp(&0)); // como el Explorador: 2 antes que 10
    nombres.into_iter().map(|n| primera.join(n)).collect()
}

pub fn anadir(hwnd: HWND) {
    if ANADIENDO.swap(true, Relaxed) {
        return;
    }
    match escoger(hwnd, tr("Un vídeo, o varias fotos, para la pantalla", "A video, or several photos, for the screen")) {
        Some(origen) => preparar(origen, Diseno::nuevo(diseno::leer(diseno::PANEL).giro), None),
        None => ANADIENDO.store(false, Relaxed),
    }
}

/// Pregunta qué parte se ve, y convierte el vídeo o las fotos en otro hilo; el panel sigue mientras tanto.
/// `viejo` es la ruta del pase que se edita: si cambian las fotos se hace otro y, ya subido, se borra ese.
fn preparar(origen: String, diseno: Diseno, viejo: Option<String>) {
    let diseno = Diseno { origen, ..diseno };
    std::thread::spawn(move || {
        let listo = std::env::temp_dir().join("panel-turzx.mp4");
        *PROGRESO.lock().unwrap() = tr("Eligiendo qué parte se ve…", "Choosing what is shown…").into();
        let eleccion = match recorte::elegir(DATOS.load(Relaxed) || viejo.is_some(), diseno.clone(), viejo) {
            Ok(Some(Eleccion { diseno: d, viejo: Some(ruta), .. })) if (d.segundos, d.lado, &d.origen) == (diseno.segundos, diseno.lado, &diseno.origen) => {
                recolocar(ruta, d);
                return acabar(&listo);
            }
            Ok(Some(mut e)) => {
                e.diseno.archivo = e.diseno.giro;
                e
            }
            Ok(None) => return acabar(&listo),
            Err(e) => {
                avisar(&e.to_string());
                return acabar(&listo);
            }
        };
        CANCELAR.store(false, Relaxed);
        CONVIRTIENDO.store(true, Relaxed);
        let (fotos, origen) = (fotos(&eleccion.diseno.origen), PathBuf::from(&eleccion.diseno.origen));
        let fase = if fotos.is_some() { tr("Preparando las fotos", "Preparing the photos") } else { tr("Convirtiendo vídeo", "Converting video") };
        *PROGRESO.lock().unwrap() = format!("{fase}…"); // hasta el primer porcentaje, o si no se sabe cuánto dura
        rotular(&format!("{fase}…"));
        avisar(&trf!("{fase}. Deja el ratón sobre el icono o abre el menú para ver cuánto lleva.", "{fase}. Hover over the icon or open the menu to see the progress."));
        let (giro, avance) = (eleccion.diseno.giro, |parte| progreso(fase, parte));
        let (r, nombre) = match fotos {
            // varias se llaman como su carpeta
            Some(f) if f.len() > 1 => {
                let carpeta = f[0].parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
                (convertir_fotos(&f, &listo, eleccion.diseno.segundos, eleccion.diseno.lado, giro, &CANCELAR, avance), nombre_seguro(Path::new(&trf!("fotos-{carpeta}.mp4", "photos-{carpeta}.mp4"))))
            }
            Some(f) => (convertir_fotos(&f, &listo, eleccion.diseno.segundos, eleccion.diseno.lado, giro, &CANCELAR, avance), nombre_seguro(&origen)),
            None => (convertir(&origen, &listo, eleccion.corte, giro, &CANCELAR, avance), nombre_seguro(&origen)),
        };
        match r {
            Ok(()) => pedir(Pedido::Subir(listo, nombre, eleccion)),
            Err(e) => {
                if e.kind() != std::io::ErrorKind::Interrupted {
                    avisar(&e.to_string());
                }
                acabar(&listo);
            }
        }
    });
}

/// Para enseñar el progreso en la ventana de ajustes. False si ya lo estaba usando un vídeo que se añade.
pub fn ocupar() -> bool {
    let libre = !ANADIENDO.swap(true, Relaxed);
    if libre {
        CANCELAR.store(false, Relaxed);
        CONVIRTIENDO.store(true, Relaxed);
    }
    libre
}

/// Ya no hace falta el archivo convertido: se puede añadir otro vídeo.
pub fn acabar(listo: &Path) {
    let _ = std::fs::remove_file(listo);
    rotular(programa_nombre());
    CONVIRTIENDO.store(false, Relaxed);
    ANADIENDO.store(false, Relaxed);
}

/// Guarda dónde van los recuadros del panel o de un vídeo que ya está en la pantalla.
fn recolocar(ruta: String, d: Diseno) {
    // la postura puede haber cambiado con la ventana abierta
    let d = if ruta == diseno::PANEL { d } else { d.con_giro(diseno::leer(&ruta).giro) };
    match diseno::guardar(&ruta, Some(&d)) {
        Ok(()) => pedir(Pedido::Colocado(ruta)),
        Err(e) => avisar(&e.to_string()),
    }
}

/// Abre la ventana para editar un pase, o los recuadros del panel o de un vídeo guardado, se esté viendo o no. El título dice cuál es.
pub fn editar(ruta: String) {
    if ANADIENDO.swap(true, Relaxed) {
        return;
    }
    let diseno = diseno::leer(&ruta);
    if fotos(&diseno.origen).is_some() {
        if estan(&diseno.origen) {
            return preparar(diseno.origen.clone(), diseno, Some(ruta));
        }
        avisar(tr("Faltan fotos de este pase en el PC: solo se pueden mover los recuadros.", "Some photos of this slideshow are missing from the PC: only the boxes can be moved."));
    }
    *PROGRESO.lock().unwrap() = tr("Editando los recuadros…", "Editing the boxes…").into();
    std::thread::spawn(move || {
        let vista = image::open(diseno::vista(&ruta)).ok().map(|i| i.into_rgb8());
        match recorte::colocar(&etiqueta(&ruta), vista, diseno) {
            Ok(Some(d)) => recolocar(ruta, d),
            Ok(None) => {}
            Err(e) => avisar(&e.to_string()),
        }
        ANADIENDO.store(false, Relaxed);
    });
}

/// Dice dónde está guardado lo elegido en la lista (None = el panel), y ofrece abrir la carpeta del PC.
pub fn ubicacion(hwnd: HWND, que: Option<String>) {
    let (texto, abrir) = match &que {
        None => {
            let c = diseno::carpeta();
            (trf!(
                "Los temas y los ajustes están en el PC:\n{}\n\nLos vídeos y los pases de fotos están en la pantalla, no en el PC. Elige uno en la lista para ver de dónde salió.",
                "Themes and settings are on the PC:\n{}\n\nVideos and slideshows are on the screen, not on the PC. Choose one in the list to see where it came from.",
                c.display()
            ), c)
        }
        Some(t) if tema::es(t) => {
            let c = tema::archivo(t);
            (trf!("Este tema está en el PC:\n{}", "This theme is on the PC:\n{}", c.display()), c)
        }
        Some(v) => {
            let origen = diseno::leer(v).origen;
            let original = PathBuf::from(origen.split(ENTRE_FOTOS).next().unwrap_or_default());
            let de = if origen.is_empty() {
                tr("No se sabe de qué archivo del PC salió.", "The PC file it came from is not known.").into()
            } else if !original.exists() {
                trf!("Se hizo con este archivo del PC, que ya no está ahí:\n{}", "It was made from this PC file, which is no longer there:\n{}", original.display())
            } else if let Some(f) = fotos(&origen).filter(|f| f.len() > 1) {
                trf!("Se hizo con {} fotos del PC, que están en:\n{}", "It was made from {} photos on the PC, which are in:\n{}", f.len(), original.with_file_name("").display())
            } else {
                trf!("Se hizo con este archivo del PC:\n{}", "It was made from this PC file:\n{}", original.display())
            };
            (trf!("Está guardado en la pantalla, donde Windows no puede entrar:\n{v}\n\n{de}", "It is stored on the screen, where Windows cannot look:\n{v}\n\n{de}"), original)
        }
    };
    let (texto, botones) = if abrir.exists() {
        (texto + tr("\n\n¿Abrir la carpeta?", "\n\nOpen the folder?"), MB_YESNO)
    } else {
        (texto, MB_OK)
    };
    let r = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(texto), &HSTRING::from(programa_nombre()), botones | MB_ICONINFORMATION | MB_SETFOREGROUND) };
    if r == IDYES {
        // a su manera: las comillas solo alrededor de la ruta
        let orden = if abrir.is_dir() { format!("\"{}\"", abrir.display()) } else { format!("/select,\"{}\"", abrir.display()) };
        avisar_si(std::process::Command::new("explorer.exe").raw_arg(orden).spawn().map(drop));
    }
}

/// Pregunta antes. Son rutas en la pantalla.
pub fn borrar(hwnd: HWND, rutas: Vec<String>) {
    let pregunta = HSTRING::from(match rutas.as_slice() {
        [] => return,
        [ruta] => {
            let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
            trf!("¿Borrar «{nombre}» de la pantalla?\n\nNo se puede deshacer.", "Delete “{nombre}” from the screen?\n\nThis cannot be undone.")
        }
        _ => trf!(
            "¿Borrar los {} vídeos de la pantalla?\n\nTambién se pierde dónde colocaste sus recuadros. No se puede deshacer.",
            "Delete all {} videos from the screen?\n\nThe layout of their boxes is lost too. This cannot be undone.",
            rutas.len()
        ),
    });
    let r = unsafe { MessageBoxW(Some(hwnd), &pregunta, &HSTRING::from(programa_nombre()), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST) };
    if r == IDYES {
        if rutas.len() > 1 {
            pedir(Pedido::Panel); // no esperar a que le toque al que se está viendo
        }
        rutas.into_iter().for_each(|ruta| pedir(Pedido::Borrar(ruta)));
    }
}

/// Si el vídeo o las fotos de los que salió siguen en el PC.
fn estan(origen: &str) -> bool {
    origen.split(ENTRE_FOTOS).all(|p| Path::new(p).is_file())
}

/// Cambia la postura del panel y, si se dice uno, de ese vídeo. De horizontal a vertical hace falta otro archivo, porque se
/// ve otra parte: se usa el que ya haya o se prepara.
pub fn girar(hwnd: HWND, video: Option<String>, giro: u8) {
    match diseno::girar_panel(giro) {
        Ok(()) => pedir(Pedido::Colocado(diseno::PANEL.into())),
        Err(e) => return avisar(&e.to_string()),
    }
    let Some(ruta) = video else { return };
    let videos = ESTADO.lock().unwrap().videos.clone();
    let actual = diseno::leer(&ruta);
    if actual.giro == giro {
        return;
    }
    if let Some(v) = diseno::version(&videos, &ruta, giro) {
        return match diseno::guardar(&v, Some(&diseno::leer(&v).con_giro(giro))) {
            Ok(()) => pedir(Pedido::Ver(v)),
            Err(e) => avisar(&e.to_string()),
        };
    }
    if ANADIENDO.swap(true, Relaxed) {
        return avisar(tr("Ya se está preparando un vídeo. Cambia la postura de este cuando acabe.", "A video is already being prepared. Change this one's orientation when it finishes."));
    }
    let guardado = Some(actual.origen.clone()).filter(|o| estan(o));
    let buscar = if guardado.is_some() { "" } else { tr("\n\nTendrás que elegir el archivo original.", "\n\nYou will have to choose the original file.") };
    let postura = diseno::giros()[giro as usize];
    let pregunta = HSTRING::from(trf!(
        "Este vídeo no está preparado para la postura «{postura}».\n¿Prepararlo ahora? Se guardará como otro vídeo.{buscar}",
        "This video is not prepared for the “{postura}” orientation.\nPrepare it now? It will be saved as another video.{buscar}"
    ));
    let r = unsafe { MessageBoxW(Some(hwnd), &pregunta, &HSTRING::from(programa_nombre()), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST) };
    let origen = if r == IDYES { guardado.or_else(|| escoger(hwnd, tr("Elige el vídeo o las fotos originales", "Choose the original video or photos"))) } else { None };
    match origen {
        Some(origen) => preparar(origen, actual.con_giro(giro), None),
        None => ANADIENDO.store(false, Relaxed),
    }
}

pub fn avisar_si(r: std::io::Result<()>) {
    if let Err(e) = r {
        avisar(&e.to_string());
    }
}

/// Si hay un vídeo o unos recuadros a medias, qué se está haciendo, y si se puede cancelar.
pub fn ocupado() -> (bool, String, bool) {
    (ANADIENDO.load(Relaxed), PROGRESO.lock().unwrap().clone(), CONVIRTIENDO.load(Relaxed))
}

pub fn parar() {
    CANCELAR.store(true, Relaxed);
    // una subida tarda unos segundos en soltarse
    *PROGRESO.lock().unwrap() = tr("Cancelando…", "Cancelling…").into();
}

/// Nombre para el menú, con & doble porque uno solo subraya la letra siguiente.
fn etiqueta(ruta: &str) -> String {
    nombre_corto(ruta).replace('&', "&&")
}

pub fn nombre_corto(ruta: &str) -> &str {
    tema::nombre_corto(ruta.rsplit('/').next().unwrap_or(ruta)).trim_end_matches(".mp4")
}

fn poner(hwnd: HWND) {
    let mut d = datos(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = AVISO;
    d.hIcon = dibujo().unwrap_or_default();
    copiar(&mut d.szTip, programa_nombre());
    // al iniciar sesión puede no haber barra de tareas todavía; se repite cuando avisa "TaskbarCreated"
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
    let _ = unsafe { DestroyIcon(d.hIcon) };
}

/// Lo de cada día; el resto está en la ventana de ajustes.
fn menu(hwnd: HWND) -> Result<()> {
    unsafe {
        let m = CreatePopupMenu()?;
        let marca = |si: bool| if si { MF_CHECKED } else { MF_STRING };
        {
            // soltarlo antes de abrir el menú: el hilo del panel también lo usa
            let e = ESTADO.lock().unwrap();
            AppendMenuW(m, marca(e.actual.is_none() && CLONADA.load(Relaxed) == 0), PANEL, w!("Panel"))?;
            if !e.videos.is_empty() {
                let videos = CreatePopupMenu()?;
                for (i, v) in e.videos.iter().enumerate() {
                    AppendMenuW(videos, marca(e.actual.as_ref() == Some(v)), PRIMERO + i, &HSTRING::from(etiqueta(v)))?;
                }
                let si = e.actual.as_deref().is_some_and(|v| !tema::es(v));
                AppendMenuW(m, MF_POPUP | marca(si), videos.0 as usize, &HSTRING::from(tr("Vídeo", "Video")))?;
            }
            let puestos = tema::lista();
            if !puestos.is_empty() {
                let temas = CreatePopupMenu()?;
                for (i, t) in puestos.iter().enumerate() {
                    AppendMenuW(temas, marca(e.actual.as_ref() == Some(t)), TEMAS + i, &HSTRING::from(etiqueta(t)))?;
                }
                let si = e.actual.as_deref().is_some_and(tema::es);
                AppendMenuW(m, MF_POPUP | marca(si), temas.0 as usize, &HSTRING::from(tr("Tema", "Theme")))?;
            }
        }
        let abiertas: Vec<_> = ventanas()?.into_iter().filter(|(_, t)| t != "Program Manager").collect();
        let (clonar, elegida) = (CreatePopupMenu()?, CLONADA.load(Relaxed));
        for (i, (h, titulo)) in abiertas.iter().enumerate() {
            let titulo = titulo.chars().take(60).collect::<String>().replace('&', "&&");
            AppendMenuW(clonar, marca(h.0 as isize == elegida), VENTANAS + i, &HSTRING::from(titulo))?;
        }
        *ABIERTAS.lock().unwrap() = abiertas.iter().map(|v| v.0.0 as isize).collect();
        AppendMenuW(m, MF_POPUP | marca(elegida != 0), clonar.0 as usize, &HSTRING::from(tr("Clonar ventana", "Mirror a window")))?;
        AppendMenuW(m, MF_SEPARATOR, 0, None)?;
        let (ocupado, progreso, convierte) = ocupado();
        if ocupado {
            AppendMenuW(m, MF_GRAYED, 0, &HSTRING::from(progreso))?;
        }
        if convierte {
            AppendMenuW(m, MF_STRING, PARAR, &HSTRING::from(tr("Cancelar", "Cancel")))?;
        }
        AppendMenuW(m, MF_STRING, AJUSTES, &HSTRING::from(tr("Ajustes…", "Settings…")))?;
        SetMenuDefaultItem(m, AJUSTES as u32, 0)?;
        AppendMenuW(m, MF_STRING, CERRAR, &HSTRING::from(tr("Salir", "Exit")))?;
        let mut p = POINT::default();
        GetCursorPos(&mut p)?;
        let _ = SetForegroundWindow(hwnd); // sin esto el menú no se cierra al pulsar fuera
        let _ = TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        DestroyMenu(m)
    }
}

fn abrir_ajustes() {
    if let Err(e) = ajustes::abrir() {
        avisar(&e.message());
    }
}

unsafe extern "system" fn mensajes(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        AVISO if lp.0 as u32 == WM_LBUTTONUP => abrir_ajustes(),
        AVISO if lp.0 as u32 == WM_RBUTTONUP => {
            if let Err(e) = menu(hwnd) {
                eprintln!("menú: {e}");
            }
        }
        WM_COMMAND => match wp.0 & 0xffff {
            PANEL => pedir(Pedido::Panel),
            CERRAR => SALIR.store(true, Relaxed), // el hilo del panel acaba el envío y cierra
            ANADIR => anadir(hwnd),
            AJUSTES => abrir_ajustes(),
            PARAR => parar(),
            n if n >= VENTANAS => {
                let v = ABIERTAS.lock().unwrap().get(n - VENTANAS).copied();
                if let Some(v) = v {
                    pedir(Pedido::Clonar(v));
                }
            }
            n if n >= TEMAS => {
                if let Some(t) = tema::lista().into_iter().nth(n - TEMAS) {
                    pedir(Pedido::Ver(t));
                }
            }
            n => {
                // shortcut: si la lista cambia con el menú abierto puede salir otro vídeo; guardar la del menú si molesta
                let v = n.checked_sub(PRIMERO).and_then(|i| ESTADO.lock().unwrap().videos.get(i).cloned());
                if let Some(v) = v {
                    pedir(Pedido::Ver(v));
                }
            }
        },
        WM_DESTROY => unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &datos(hwnd));
            PostQuitMessage(0);
        },
        _ if msg == BARRA_CREADA.load(Relaxed) => poner(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Pone el icono, ejecuta `trabajo` en otro hilo y vuelve cuando este termina.
pub fn mostrar(trabajo: impl FnOnce(Receiver<Pedido>) + Send + 'static) -> Result<()> {
    unsafe {
        BARRA_CREADA.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let programa = GetModuleHandleW(None)?.into();
        let clase = w!("PanelTurzx");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(mensajes),
            hInstance: programa,
            lpszClassName: clase,
            ..Default::default()
        });
        // oculta pero normal: las ventanas "solo de mensajes" no reciben "TaskbarCreated"
        let hwnd = CreateWindowExW(Default::default(), clase, w!("Panel TURZX"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(programa), None)?;
        let destino = hwnd.0 as isize;
        VENTANA.store(destino, Relaxed);
        poner(hwnd);
        // WM_POWERBROADCAST no sirve: llega cuando el PC ya se está durmiendo
        let avisos = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(energia), ..Default::default() };
        let mut registro = std::ptr::null_mut();
        // si falla, lo demás funciona igual
        let _ = PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, HANDLE((&raw const avisos) as _), &mut registro);
        let (cola, pedidos) = channel();
        let _ = PEDIDOS.set(cola);
        std::thread::spawn(move || {
            trabajo(pedidos);
            let _ = PostMessageW(Some(HWND(destino as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        });
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if ajustes::teclado(&m) {
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // que ffmpeg no siga solo después de salir, ni quede medio vídeo en la pantalla
        CANCELAR.store(true, Relaxed);
        for _ in 0..200 {
            if !CONVIRTIENDO.load(Relaxed) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textos_del_menu() {
        assert_eq!(etiqueta("/mnt/SDCARD/video/a&b.mp4"), "a&&b");
        let mut d = [0; 4];
        copiar(&mut d, "abcdef");
        assert_eq!(d, [97, 98, 99, 0]);
    }
}
