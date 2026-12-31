// SPDX-License-Identifier: GPL-3.0-or-later
//! Icono junto al reloj de Windows, con un menú para elegir qué sale en la pantalla.
use crate::diseno::{self, Diseno};
use crate::brillo::{self, Brillo, NIVELES};
use crate::{medidas, recorte};
use panel_turzx::idioma::tr;
use panel_turzx::trf;
use panel_turzx::video::{convertir, nombre_seguro};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

pub enum Pedido {
    Panel,
    /// Ruta en la pantalla.
    Video(String),
    /// Se ha cambiado la postura del panel.
    Girar,
    /// Poner o quitar la información sobre el vídeo.
    Datos,
    /// Poner o quitar uno de los datos del PC.
    Medida(u32),
    /// Ruta en la pantalla.
    Borrar(String),
    /// Se ha cambiado dónde van la información de este vídeo.
    Colocado(String),
    /// Archivo ya convertido, que se borra al subirlo, su nombre y lo que se eligió para él.
    Subir(PathBuf, String, recorte::Eleccion),
}

/// Lo que muestra el menú; lo actualiza el hilo del panel.
pub struct Estado {
    /// Rutas de los vídeos guardados en la pantalla.
    pub videos: Vec<String>,
    /// El que se está viendo; None = el panel.
    pub actual: Option<String>,
}

pub static ESTADO: Mutex<Estado> = Mutex::new(Estado { videos: Vec::new(), actual: None });
/// Si se ven la información sobre el vídeo.
pub static DATOS: AtomicBool = AtomicBool::new(true);
static PEDIDOS: OnceLock<Sender<Pedido>> = OnceLock::new();
/// Lo que se está haciendo con el vídeo que se añade, para el menú y el texto del icono.
static PROGRESO: Mutex<String> = Mutex::new(String::new());
static CONVIRTIENDO: AtomicBool = AtomicBool::new(false);
static CANCELAR: AtomicBool = AtomicBool::new(false);
static ANADIENDO: AtomicBool = AtomicBool::new(false);
static VENTANA: AtomicIsize = AtomicIsize::new(0);
pub static SALIR: AtomicBool = AtomicBool::new(false);
static BARRA_CREADA: AtomicU32 = AtomicU32::new(0);

const AVISO: u32 = WM_APP + 1;
const PANEL: usize = 1;
const CERRAR: usize = 2;
const ANADIR: usize = 3;
const CON_DATOS: usize = 4;
const PARAR: usize = 5;
const BORRAR_TODOS: usize = 6;
const GIRO: usize = 10;
const NIVEL: usize = 20;
const APAGAR: usize = 30;
const DESDE: usize = 40;
const HASTA: usize = 70;
const PRIMERO: usize = 100;
const BORRAR: usize = 10_000;
const EDITAR: usize = 20_000;
const MEDIDA: usize = 30_000;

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
    let texto = format!("{fase}: {:.0} %", (parte * 100.0).floor());
    let mut p = PROGRESO.lock().unwrap();
    if *p != texto {
        rotular(&texto);
        *p = texto;
    }
}

fn pedir(p: Pedido) {
    if let Some(cola) = PEDIDOS.get() {
        let _ = cola.send(p); // solo falla si el hilo del panel ya acabó
    }
}

/// Pide un vídeo del PC.
fn escoger(hwnd: HWND, titulo: &str) -> Option<PathBuf> {
    let titulo = HSTRING::from(titulo);
    let (tipos, todos) = tr(("Vídeos", "Todos los archivos"), ("Videos", "All files"));
    let filtro = HSTRING::from(format!("{tipos}\0*.mp4;*.mkv;*.mov;*.avi;*.webm;*.wmv;*.m4v;*.gif\0{todos}\0*.*\0"));
    let mut ruta = [0u16; 4096];
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtro.as_ptr()),
        lpstrFile: PWSTR(ruta.as_mut_ptr()),
        nMaxFile: ruta.len() as u32,
        lpstrTitle: PCWSTR(titulo.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return None;
    }
    let fin = ruta.iter().position(|&c| c == 0).unwrap_or(ruta.len());
    Some(PathBuf::from(String::from_utf16_lossy(&ruta[..fin])))
}

fn anadir(hwnd: HWND) {
    if ANADIENDO.swap(true, Relaxed) {
        return;
    }
    match escoger(hwnd, tr("Vídeo para la pantalla", "Video for the screen")) {
        Some(origen) => preparar(origen, Diseno::nuevo(diseno::leer(diseno::PANEL).giro)),
        None => ANADIENDO.store(false, Relaxed),
    }
}

/// Pregunta qué parte se ve, y convierte el vídeo en otro hilo; el panel sigue mientras tanto.
fn preparar(origen: PathBuf, diseno: Diseno) {
    let diseno = Diseno { origen: origen.to_string_lossy().into(), ..diseno };
    std::thread::spawn(move || {
        let listo = std::env::temp_dir().join("panel-turzx.mp4");
        *PROGRESO.lock().unwrap() = tr("Eligiendo qué parte se ve…", "Choosing what is shown…").into();
        let eleccion = match recorte::elegir(&origen, DATOS.load(Relaxed), diseno) {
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
        *PROGRESO.lock().unwrap() = tr("Convirtiendo vídeo…", "Converting video…").into(); // hasta el primer porcentaje, o si no se sabe cuánto dura
        rotular(tr("Convirtiendo vídeo…", "Converting video…"));
        avisar(tr("Convirtiendo el vídeo. Deja el ratón sobre el icono o abre el menú para ver cuánto lleva.", "Converting the video. Hover over the icon or open the menu to see the progress."));
        let r = convertir(&origen, &listo, eleccion.corte, eleccion.diseno.giro, &CANCELAR, |parte| progreso(tr("Convirtiendo vídeo", "Converting video"), parte));
        match r {
            Ok(()) => pedir(Pedido::Subir(listo, nombre_seguro(&origen), eleccion)),
            Err(e) => {
                if e.kind() != std::io::ErrorKind::Interrupted {
                    avisar(&e.to_string());
                }
                acabar(&listo);
            }
        }
        CONVIRTIENDO.store(false, Relaxed);
    });
}

/// Ya no hace falta el archivo convertido: se puede añadir otro vídeo.
pub fn acabar(listo: &Path) {
    let _ = std::fs::remove_file(listo);
    rotular(programa_nombre());
    ANADIENDO.store(false, Relaxed);
}

/// Abre la ventana para editar los recuadros de un vídeo guardado, se esté viendo o no. El título dice cuál es.
fn editar(i: usize) {
    let Some(ruta) = ESTADO.lock().unwrap().videos.get(i).cloned() else { return };
    if ANADIENDO.swap(true, Relaxed) {
        return;
    }
    *PROGRESO.lock().unwrap() = tr("Editando los recuadros…", "Editing the boxes…").into();
    std::thread::spawn(move || {
        let vista = image::open(diseno::vista(&ruta)).ok().map(|i| i.into_rgb8());
        let r = recorte::colocar(&etiqueta(&ruta), vista, diseno::leer(&ruta)).and_then(|d| match d {
            // la postura puede haber cambiado con la ventana abierta
            Some(d) => diseno::guardar(&ruta, Some(&d.con_giro(diseno::leer(&ruta).giro))).map(|_| pedir(Pedido::Colocado(ruta))),
            None => Ok(()),
        });
        if let Err(e) = r {
            avisar(&e.to_string());
        }
        ANADIENDO.store(false, Relaxed);
    });
}

/// Uno, o todos con None. La lista puede haber cambiado con el menú abierto: se borra lo que dice la pregunta.
fn borrar(hwnd: HWND, cual: Option<usize>) {
    let mut rutas = ESTADO.lock().unwrap().videos.clone();
    if let Some(i) = cual {
        rutas = rutas.get(i).cloned().into_iter().collect();
    }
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

/// Cambia la postura del panel y del vídeo que se esté viendo. De horizontal a vertical hace falta otro archivo, porque se
/// ve otra parte: se usa el que ya haya o se prepara.
fn girar(hwnd: HWND, giro: u8) {
    match diseno::guardar(diseno::PANEL, Some(&Diseno::nuevo(giro))) {
        Ok(()) => pedir(Pedido::Girar),
        Err(e) => return avisar(&e.to_string()),
    }
    let (ruta, videos) = {
        let e = ESTADO.lock().unwrap();
        let Some(ruta) = e.actual.clone() else { return };
        (ruta, e.videos.clone())
    };
    let actual = diseno::leer(&ruta);
    if actual.giro == giro {
        return;
    }
    if let Some(v) = diseno::version(&videos, &ruta, giro) {
        return match diseno::guardar(&v, Some(&diseno::leer(&v).con_giro(giro))) {
            Ok(()) => pedir(Pedido::Video(v)),
            Err(e) => avisar(&e.to_string()),
        };
    }
    if ANADIENDO.swap(true, Relaxed) {
        return avisar(tr("Ya se está preparando un vídeo. Cambia la postura de este cuando acabe.", "A video is already being prepared. Change this one's orientation when it finishes."));
    }
    let guardado = Some(PathBuf::from(&actual.origen)).filter(|o| o.is_file());
    let buscar = if guardado.is_some() { "" } else { tr("\n\nTendrás que elegir el archivo original.", "\n\nYou will have to choose the original file.") };
    let postura = diseno::giros()[giro as usize];
    let pregunta = HSTRING::from(trf!(
        "Este vídeo no está preparado para la postura «{postura}».\n¿Prepararlo ahora? Se guardará como otro vídeo.{buscar}",
        "This video is not prepared for the “{postura}” orientation.\nPrepare it now? It will be saved as another video.{buscar}"
    ));
    let r = unsafe { MessageBoxW(Some(hwnd), &pregunta, &HSTRING::from(programa_nombre()), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST) };
    let origen = if r == IDYES { guardado.or_else(|| escoger(hwnd, tr("Elige el vídeo original", "Choose the original video"))) } else { None };
    match origen {
        Some(origen) => preparar(origen, actual.con_giro(giro)),
        None => ANADIENDO.store(false, Relaxed),
    }
}

/// El hilo del panel lo manda a la pantalla enseguida.
fn iluminar(b: Brillo) {
    if let Err(e) = brillo::cambiar(b) {
        avisar(&e.to_string());
    }
}

/// Nombre para el menú, con & doble porque uno solo subraya la letra siguiente.
fn etiqueta(ruta: &str) -> String {
    ruta.rsplit('/').next().unwrap_or(ruta).trim_end_matches(".mp4").replace('&', "&&")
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

fn menu(hwnd: HWND) -> Result<()> {
    unsafe {
        let m = CreatePopupMenu()?;
        let (videos, editables, borrables) = (CreatePopupMenu()?, CreatePopupMenu()?, CreatePopupMenu()?);
        let marca = |si: bool| if si { MF_CHECKED } else { MF_STRING };
        {
            // soltarlo antes de abrir el menú: el hilo del panel también lo usa
            let e = ESTADO.lock().unwrap();
            AppendMenuW(m, marca(e.actual.is_none()), PANEL, w!("Panel"))?;
            for (i, v) in e.videos.iter().enumerate() {
                AppendMenuW(videos, marca(e.actual.as_ref() == Some(v)), PRIMERO + i, &HSTRING::from(etiqueta(v)))?;
                AppendMenuW(editables, marca(e.actual.as_ref() == Some(v)), EDITAR + i, &HSTRING::from(etiqueta(v)))?;
                AppendMenuW(borrables, MF_STRING, BORRAR + i, &HSTRING::from(etiqueta(v)))?;
            }
            if !e.videos.is_empty() {
                AppendMenuW(videos, MF_SEPARATOR, 0, None)?;
            }
            if e.videos.len() > 1 {
                AppendMenuW(borrables, MF_SEPARATOR, 0, None)?;
                AppendMenuW(borrables, MF_STRING, BORRAR_TODOS, &HSTRING::from(tr("Borrar todos…", "Delete all…")))?;
            }
            AppendMenuW(m, MF_POPUP | marca(e.actual.is_some()), videos.0 as usize, &HSTRING::from(tr("Vídeo", "Video")))?;
        }
        AppendMenuW(videos, marca(DATOS.load(Relaxed)), CON_DATOS, &HSTRING::from(tr("Información encima", "Info on top")))?;
        if ANADIENDO.load(Relaxed) {
            AppendMenuW(videos, MF_GRAYED, ANADIR, &HSTRING::from(PROGRESO.lock().unwrap().as_str()))?;
        } else {
            AppendMenuW(videos, MF_STRING, ANADIR, &HSTRING::from(tr("Añadir vídeo…", "Add video…")))?;
        }
        if CONVIRTIENDO.load(Relaxed) {
            AppendMenuW(videos, MF_STRING, PARAR, &HSTRING::from(tr("Cancelar conversión", "Cancel conversion")))?;
        }
        let vacio = if GetMenuItemCount(Some(borrables)) == 0 { MF_GRAYED } else { MF_STRING };
        let puede = if ANADIENDO.load(Relaxed) { MF_GRAYED } else { vacio };
        AppendMenuW(videos, MF_POPUP | puede, editables.0 as usize, &HSTRING::from(tr("Editar recuadros", "Edit boxes")))?;
        AppendMenuW(videos, MF_POPUP | vacio, borrables.0 as usize, &HSTRING::from(tr("Borrar vídeo", "Delete video")))?;
        let visto = ESTADO.lock().unwrap().actual.clone(); // la postura de lo que se está viendo
        let (posturas, giro) = (CreatePopupMenu()?, diseno::leer(visto.as_deref().unwrap_or(diseno::PANEL)).giro as usize);
        for (i, nombre) in diseno::giros().into_iter().enumerate() {
            AppendMenuW(posturas, marca(i == giro), GIRO + i, &HSTRING::from(nombre[..1].to_uppercase() + &nombre[1..]))?;
        }
        AppendMenuW(m, MF_POPUP, posturas.0 as usize, &HSTRING::from(tr("Postura", "Orientation")))?;
        let elegibles = CreatePopupMenu()?;
        for &id in medidas::catalogo() {
            AppendMenuW(elegibles, marca(medidas::visto(id)), MEDIDA + id as usize, &HSTRING::from(medidas::etiqueta(id)))?;
        }
        AppendMenuW(m, MF_POPUP, elegibles.0 as usize, &HSTRING::from(tr("Datos del PC", "PC stats")))?;
        let (luz, b) = (CreatePopupMenu()?, brillo::actual());
        for (i, n) in NIVELES.into_iter().enumerate() {
            AppendMenuW(luz, marca(b.nivel == Some(n)), NIVEL + i, &HSTRING::from(format!("{n} %")))?;
        }
        AppendMenuW(luz, MF_SEPARATOR, 0, None)?;
        AppendMenuW(luz, marca(b.apagar), APAGAR, &HSTRING::from(trf!("Apagada de {}:00 a {}:00", "Off from {}:00 to {}:00", b.desde, b.hasta)))?;
        for (id, texto, hora) in [(DESDE, tr("Se apaga a las", "Turns off at"), b.desde), (HASTA, tr("Se enciende a las", "Turns on at"), b.hasta)] {
            let horas = CreatePopupMenu()?;
            for h in 0..24 {
                AppendMenuW(horas, marca(h == hora), id + h as usize, &HSTRING::from(format!("{h}:00")))?;
            }
            AppendMenuW(luz, MF_POPUP, horas.0 as usize, &HSTRING::from(texto))?;
        }
        AppendMenuW(m, MF_POPUP, luz.0 as usize, &HSTRING::from(tr("Brillo", "Brightness")))?;
        AppendMenuW(m, MF_STRING, CERRAR, &HSTRING::from(tr("Salir", "Exit")))?;
        let mut p = POINT::default();
        GetCursorPos(&mut p)?;
        let _ = SetForegroundWindow(hwnd); // sin esto el menú no se cierra al pulsar fuera
        let _ = TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        DestroyMenu(m)
    }
}

unsafe extern "system" fn mensajes(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        AVISO if matches!(lp.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => {
            if let Err(e) = menu(hwnd) {
                eprintln!("menú: {e}");
            }
        }
        WM_COMMAND => match wp.0 & 0xffff {
            PANEL => pedir(Pedido::Panel),
            CERRAR => SALIR.store(true, Relaxed), // el hilo del panel acaba el envío y cierra
            ANADIR => anadir(hwnd),
            CON_DATOS => pedir(Pedido::Datos),
            n @ GIRO..=13 => girar(hwnd, (n - GIRO) as u8),
            n @ NIVEL..=24 => iluminar(Brillo { nivel: Some(NIVELES[n - NIVEL]), ..brillo::actual() }),
            APAGAR => iluminar(Brillo { apagar: !brillo::actual().apagar, ..brillo::actual() }),
            n @ DESDE..=63 => iluminar(Brillo { apagar: true, desde: (n - DESDE) as u16, ..brillo::actual() }),
            n @ HASTA..=93 => iluminar(Brillo { apagar: true, hasta: (n - HASTA) as u16, ..brillo::actual() }),
            PARAR => CANCELAR.store(true, Relaxed),
            BORRAR_TODOS => borrar(hwnd, None),
            n if n >= MEDIDA => pedir(Pedido::Medida((n - MEDIDA) as u32)),
            n if n >= EDITAR => editar(n - EDITAR),
            n if n >= BORRAR => borrar(hwnd, Some(n - BORRAR)),
            n => {
                // shortcut: si la lista cambia con el menú abierto puede salir otro vídeo; guardar la del menú si molesta
                let v = n.checked_sub(PRIMERO).and_then(|i| ESTADO.lock().unwrap().videos.get(i).cloned());
                if let Some(v) = v {
                    pedir(Pedido::Video(v));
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
        let (cola, pedidos) = channel();
        let _ = PEDIDOS.set(cola);
        std::thread::spawn(move || {
            trabajo(pedidos);
            let _ = PostMessageW(Some(HWND(destino as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        });
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // que ffmpeg no siga solo después de salir
        CANCELAR.store(true, Relaxed);
        for _ in 0..60 {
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
