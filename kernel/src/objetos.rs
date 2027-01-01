//! Objetos del kernel, llaves (capacidades) y canales (C12, S1).
//!
//! Un proceso no nombra los objetos: tiene llaves, que son números de su propia tabla. Cada llave apunta a un objeto
//! con unos derechos. Las llaves se pueden mandar por un canal: salen de la tabla de quien manda y entran en la de
//! quien recibe, con los mismos derechos o menos, nunca más.

use crate::cerrojo::Cerrojo;
use crate::planificador::{self, ColaEspera, HiloRef};
use alloc::collections::VecDeque;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub const LEER: u32 = 1 << 0;
pub const ESCRIBIR: u32 = 1 << 1;
pub const TRANSFERIR: u32 = 1 << 2;
pub const TODOS: u32 = LEER | ESCRIBIR | TRANSFERIR;
/// No es un derecho sino una restricción (S4): la llave se puede transferir una vez, y quien la recibe (por un canal o
/// al nacer) se queda sin el derecho de transferirla. Así `inicio` da a un controlador su llave de aparato sin que este
/// pueda pasársela a otro. Al duplicar, la restricción se hereda: no se quita nunca.
pub const UNA_VEZ: u32 = 1 << 3;

pub const MAX_DATOS: usize = 256;
pub const MAX_LLAVES: usize = 8;
/// Límites por proceso y por canal, para que un proceso no se coma la memoria del kernel (auditoría, hallazgo 8).
/// Son límites de forma; lo que cuesta cada cosa se cobra además al cupo del grupo (C42).
pub const MAX_TABLA: usize = 1024;
pub const MAX_COLA: usize = 16;

#[derive(Clone)]
pub enum Objeto {
    /// Un extremo de un canal. Cuando se suelta su última llave, ese lado se cierra (C40).
    Extremo(Arc<Punta>),
    /// Un objeto de memoria (C13, S3): páginas físicas que se pueden proyectar en varios procesos.
    Memoria(Arc<Memoria>),
    /// Registros de un aparato (C20): un tramo físico de periféricos que se puede proyectar en un proceso.
    Registros { fisica: u64, tamano: u64 },
    /// Memoria del firmware (C50): la de la VideoCore, fuera de la RAM del kernel. Se proyecta como los registros, pero
    /// como memoria normal sin caché. Solo la crea el kernel, para `inicio`. Quien la tiene puede escribir en toda la
    /// memoria de la VideoCore, también la del propio firmware: es para el compositor, de confianza.
    Firmware { fisica: u64, tamano: u64 },
    /// Puertos de E/S de un PC (X6): de `primero` a `primero + cuantos - 1`. Con `puertos_permitir`, el proceso los usa
    /// con `in` y `out` desde el anillo 3. Solo la crea el kernel, en x86 (la de COM1, para la consola).
    Puertos { primero: u32, cuantos: u32 },
    /// Una interrupción de aparato (C20): llega como mensaje a un canal.
    Interrupcion(Arc<crate::interrupciones::Interrupcion>),
    /// Un temporizador (C49): avisa por un canal pasado un plazo, una vez o cada cierto tiempo.
    Temporizador(Arc<crate::temporizadores::Temporizador>),
    /// Un proceso visto desde fuera (C39): con escribir se mata, con leer se espera a que acabe.
    Proceso(Arc<Control>),
    /// Permiso para crear memoria DMA (C46): de qué zona, y cuánto hay que sumar a la física para tener la dirección de
    /// bus. Solo lo da el kernel, a los controladores que lo necesitan.
    PermisoDma(Arc<crate::memoria::PermisoDma>),
    /// El registro del sistema (C48): con leer se saca, y quien lo saca es la consola. Solo lo da el kernel.
    Registro,
    /// Permiso para pedir la clase de plazo (S3): con escribir, la llamada 28. Solo lo da el kernel, y `inicio` lo
    /// reparte al sonido (y, cuando lo use, al compositor).
    PermisoPlazo,
    /// Permiso para tener página 0 (H4, S3): con escribir, la llamada 45 proyecta un objeto de una página en la dirección
    /// 0, de solo lectura (ExecBase en la dirección 4 de la caja Amiga). Solo lo da el kernel, y `inicio` lo da a la
    /// caja Amiga y a nadie más.
    PermisoPaginaCero,
    /// Permiso para apagar o reiniciar la máquina (decisión del usuario del 2026-11-13): con escribir, la llamada 51.
    /// Solo lo da el kernel, a `inicio`, que se lo manda a `sesiones` y a nadie más.
    PermisoApagar,
    /// Permiso para escuchar el aviso de memoria baja (S3): con escribir, la llamada 53. Solo lo da el kernel, a
    /// `inicio`, que se lo manda a `sesiones` y a nadie más.
    PermisoMemoria,
    /// Permiso para poner la hora del calendario (S13): con escribir, la llamada 39 con `x0` = 1. Solo lo da el kernel,
    /// y `inicio` lo da a `hora` (el servicio que la toma de la red) y a nadie más.
    PermisoReloj,
    /// Permiso para leer y escribir las variables de arranque de la NVRAM de UEFI (S32, solo x86): con escribir, la
    /// llamada 64. Solo lo da el kernel, a `inicio`, que lo da al servicio `instalador` (en vivo) y a nadie más.
    PermisoVariables,
    /// Un grupo de procesos con su cupo (C42): con escribir se crean procesos en él y se mata; con leer se mira el uso.
    Grupo(Arc<crate::cupo::Cupo>),
    /// Permiso para crear máquinas virtuales (caja Linux, H9): con escribir, la llamada 45. Solo lo da el kernel, a
    /// `inicio`, que lo da al servicio `caja-linux`.
    PermisoMaquina,
    /// Una máquina virtual (H9; en x86, X10): con escribir se corre (llamada 46). Se para y se suelta al cerrar su última
    /// llave.
    Maquina(Arc<crate::maquinas::Maquina>),
    /// Un aparato del PCIe que se puede pasar a una máquina virtual (X11, solo x86): con escribir, la llamada 60. Solo
    /// lo crea el kernel; el aparato ya no es de ningún servicio.
    #[cfg(target_arch = "x86_64")]
    AparatoPci(Arc<crate::pasar::Aparato>),
    /// Una llave revocable (C41): apunta al objeto a través de un intermediario que se puede vaciar.
    Revocable(Arc<Revocable>),
    /// La llave con la que se revoca: vacía el intermediario, y todas las llaves que pasan por él dejan de valer.
    Revocador(Arc<Revocable>),
}

/// El intermediario de las llaves revocables (C41).
pub struct Revocable {
    objeto: Cerrojo<Option<Objeto>>,
    /// Proyecciones de memoria hechas a través de este intermediario (C45): al revocar se quitan.
    /// Con cada una, si ya está hecha: las pendientes no se purgan (segunda vuelta de la auditoría, A4).
    proyecciones: Cerrojo<Vec<(alloc::sync::Weak<Proceso>, u64, bool)>>,
    /// Cuántos intermediarios hay por debajo, contando este: como mucho `MAX_REVOCABLES` (C43, auditoría C1).
    profundidad: u32,
    /// A verdadero al revocarse o al soltarse. La comparten quienes vigilan este intermediario sin sujetarlo
    /// (temporizadores e interrupciones): la leen sin crear un `Arc`, que podría ser el último y soltar una cadena con
    /// cerrojos tomados (tercera vuelta de la auditoría de la fase 4, A5).
    caido: Arc<core::sync::atomic::AtomicBool>,
    _cargo: crate::cupo::Cargo,
}

impl Drop for Revocable {
    fn drop(&mut self) {
        self.caido.store(true, core::sync::atomic::Ordering::Release);
    }
}

/// Intermediarios dentro de intermediarios, como mucho. Soltar una cadena va por recursión, y `ver` la recorre.
pub const MAX_REVOCABLES: u32 = 4;

impl Revocable {
    /// Un intermediario para `objeto`, cobrado a `cupo`. `None` si ya hay `MAX_REVOCABLES` por debajo (contando los
    /// revocadores: un revocador también lleva su intermediario) o si no cabe en el cupo.
    pub fn nuevo(objeto: Objeto, cupo: &Arc<crate::cupo::Cupo>) -> Option<Self> {
        let debajo = match &objeto {
            Objeto::Revocable(r) | Objeto::Revocador(r) => r.profundidad,
            _ => 0,
        };
        if debajo + 1 > MAX_REVOCABLES {
            return None;
        }
        let cargo = cupo.cobrar(crate::cupo::COSTE_REVOCABLE)?;
        let caido = Arc::new(core::sync::atomic::AtomicBool::new(false));
        Some(Self { objeto: Cerrojo::new(Some(objeto)), proyecciones: Cerrojo::default(), profundidad: debajo + 1, caido, _cargo: cargo })
    }

    /// Revoca: suelta el objeto (fuera del cerrojo). Si era lo último que lo tenía, se libera; un lado de canal se
    /// cierra. Si es memoria, se quitan las proyecciones que se hicieron a través de este intermediario (C45).
    pub fn revocar(&self) {
        self.caido.store(true, core::sync::atomic::Ordering::Release);
        let objeto = self.objeto.tomar().take();
        if let Some(m) = objeto.as_ref().and_then(memoria_de) {
            let proyecciones = core::mem::take(&mut *self.proyecciones.tomar());
            for (p, va, _) in proyecciones {
                if let Some(p) = p.upgrade() {
                    p.espacio.tomar().quitar_proyeccion(va, Some(&m), Some(self.id()));
                }
            }
        }
        drop(objeto);
    }

    /// Un número que identifica este intermediario en las proyecciones del espacio (solo para comparar).
    pub fn id(&self) -> usize {
        self as *const Self as usize
    }

    /// Apunta una proyección a punto de hacerse a través de este intermediario, como pendiente. Falso si no cabe. Si
    /// la lista está llena, antes purga las hechas que ya no están (de procesos muertos o quitadas con
    /// `memoria_quitar`; M2), nunca las pendientes, que aún no se ven en el espacio (A4). Solo al llenarse, y soltando
    /// los procesos fuera del cerrojo (B15).
    pub fn apuntar_proyeccion(&self, p: &Arc<Proceso>, va: u64) -> bool {
        let mut soltar: Vec<Arc<Proceso>> = Vec::new();
        let bien = {
            let mut v = self.proyecciones.tomar();
            if v.len() >= MAX_PROYECCIONES_REVOCABLE {
                let id = self.id();
                let _ = soltar.try_reserve(v.len());
                v.retain(|(w, va, hecha)| {
                    if !*hecha {
                        return w.strong_count() > 0;
                    }
                    match w.upgrade() {
                        None => false,
                        Some(q) => {
                            let sigue = q.espacio.tomar().proyectada_via(*va, id);
                            if soltar.len() < soltar.capacity() {
                                soltar.push(q);
                            }
                            sigue
                        }
                    }
                });
            }
            if v.len() >= MAX_PROYECCIONES_REVOCABLE || v.try_reserve(1).is_err() {
                false
            } else {
                v.push((Arc::downgrade(p), va, false));
                true
            }
        };
        drop(soltar);
        bien
    }

    /// La proyección apuntada como pendiente ya está hecha (A4).
    pub fn confirmar_proyeccion(&self, p: &Arc<Proceso>, va: u64) {
        let pw = Arc::as_ptr(p);
        if let Some(e) = self.proyecciones.tomar().iter_mut().find(|(w, v, h)| !*h && *v == va && core::ptr::eq(w.as_ptr(), pw)) {
            e.2 = true;
        }
    }

    /// La proyección apuntada como pendiente no se llegó a hacer: fuera de la lista.
    pub fn retirar_proyeccion(&self, p: &Arc<Proceso>, va: u64) {
        let pw = Arc::as_ptr(p);
        let mut v = self.proyecciones.tomar();
        if let Some(i) = v.iter().position(|(w, x, h)| !*h && *x == va && core::ptr::eq(w.as_ptr(), pw)) {
            v.swap_remove(i);
        }
    }

    /// La marca que se pone al revocarse o soltarse este intermediario, para vigilarlo sin sujetarlo (A5).
    pub fn vigia(&self) -> Arc<core::sync::atomic::AtomicBool> {
        self.caido.clone()
    }

    /// ¿Ya está revocado?
    pub fn revocado(&self) -> bool {
        self.objeto.tomar().is_none()
    }
}

/// Proyecciones apuntadas en un intermediario, como mucho.
const MAX_PROYECCIONES_REVOCABLE: usize = 256;

/// El objeto de memoria detrás de `o`, atravesando intermediarios.
fn memoria_de(o: &Objeto) -> Option<Arc<Memoria>> {
    match o {
        Objeto::Memoria(m) => Some(m.clone()),
        Objeto::Revocable(r) => r.objeto.tomar().as_ref().and_then(memoria_de),
        _ => None,
    }
}

/// Cómo acabó un proceso (C39).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fin {
    /// Llamó a `salir` con este código.
    Salida(u64),
    /// Lo mató alguien con su llave.
    Matado,
    /// Murió por un fallo (una excepción en EL0).
    Fallo,
}

impl Fin {
    /// Para `proceso_esperar`: (clase, código). Clase 0 salida, 1 matado, 2 fallo.
    pub fn valores(self) -> (u64, u64) {
        match self {
            Fin::Salida(c) => (0, c),
            Fin::Matado => (1, 0),
            Fin::Fallo => (2, 0),
        }
    }
}

/// ¿Mandar `l` por `canal` haría un ciclo? Un lado del mismo canal, o una interrupción que avisa a ese canal.
pub fn forma_ciclo(l: &Llave, canal: &Arc<Canal>) -> bool {
    match &l.objeto {
        Objeto::Extremo(p) => Arc::ptr_eq(p.canal(), canal),
        Objeto::Interrupcion(i) => i.destino().is_some_and(|c| Arc::ptr_eq(&c, canal)),
        Objeto::Temporizador(t) => t.destino().is_some_and(|c| Arc::ptr_eq(&c, canal)),
        // Un revocador lleva dentro su objeto: si es un lado de este canal, también es un ciclo (auditoría, M1).
        Objeto::Revocador(r) => r.objeto.tomar().as_ref().is_some_and(|o| forma_ciclo(&Llave::nueva(o.clone(), 0), canal)),
        // Y una revocable, que puede estar dentro de un revocador (auditoría de la fase 4, B1).
        Objeto::Revocable(r) => r.objeto.tomar().as_ref().is_some_and(|o| forma_ciclo(&Llave::nueva(o.clone(), 0), canal)),
        _ => false,
    }
}

/// Lo que se sabe de un proceso desde fuera (C39). La llave de proceso apunta aquí y no al proceso, así que tenerla
/// no mantiene viva su memoria: el proceso se libera al salir su último hilo, haya llaves o no.
#[derive(Default)]
pub struct Control {
    pub estado: Cerrojo<EstadoProceso>,
    /// Su número de proceso en el kernel (U6): no se repite; 0 en los que no lanza `procesos::lanzar`.
    pub pid: u64,
}

/// El siguiente número de proceso (U6). Empieza en 1: el 0 es "ninguno".
pub static SIGUIENTE_PID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

#[derive(Default)]
pub struct EstadoProceso {
    /// Sus hilos vivos. Cada hilo se quita de aquí al morir (`planificador::terminar_actual`), con el cerrojo
    /// tomado; mientras alguien lo tiene, ningún hilo de la lista puede liberarse.
    pub hilos: Vec<HiloRef>,
    /// Cómo acabó, cuando ya no le quedan hilos.
    pub fin: Option<Fin>,
    /// Hilos bloqueados en `proceso_esperar`.
    pub esperando: ColaEspera,
    /// Lo han matado (C43, M2): los hilos que se apunten después nacen marcados.
    pub matado: bool,
    /// Canales a los que avisar cuando acabe (K7, `proceso_avisar`).
    pub avisos: Vec<AvisoFin>,
    /// Los hilos creados con `hilo_crear` (llamada 40), vivos o acabados, hasta que alguien se une a ellos.
    pub registro: Vec<RegistroHilo>,
    /// Hilos bloqueados en `hilo_unir` (llamada 41). Se despiertan cada vez que acaba un hilo del proceso.
    pub unen: ColaEspera,
    /// Cómo acabará el proceso cuando muera su último hilo, si lo decidió antes otro hilo: `proceso_salir` (44) o un
    /// fallo. Sin esto, el último hilo, que muere marcado, diría "matado".
    pub fin_pendiente: Option<Fin>,
}

/// Un hilo creado con `hilo_crear` (docs/diseño/hilos-de-usuario.md): su número, cómo acabó y lo que costó al grupo.
/// El coste se devuelve al unirse a él o al acabar el proceso, no al acabar el hilo: así un programa que crea hilos sin
/// unirse a ellos topa con su cupo.
pub struct RegistroHilo {
    pub id: u64,
    pub fin: Option<Fin>,
    pub _cargo: crate::cupo::Cargo,
}

/// Hilos vivos o sin unir por proceso, como mucho (llamada 40): un tope de forma, como `MAX_TABLA`. Lo que cuestan lo
/// para además el cupo del grupo.
pub const MAX_HILOS: usize = 256;

/// Los bytes de un aviso del kernel (interrupción, temporizador, fin de proceso), o `None` si no queda montón (S1):
/// quien avisa lo reintenta o lo pierde, pero no hay pánico.
pub fn bytes_aviso(b: &[u8]) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(b.len()).ok()?;
    v.extend_from_slice(b);
    Some(v)
}

/// Lo más de avisos de fin que se apuntan en un proceso (K7): cada uno sujeta un canal.
pub const MAX_AVISOS: usize = 16;

/// Un aviso de fin de proceso (K7): cuando acabe, se escribe en `canal` desde `lado` un mensaje de 16 bytes, clase y
/// código como en `proceso_esperar` (u64 little-endian), con `marca`, como hace un temporizador. Si se revoca una de
/// las llaves por las que se pidió (`via`), no se manda.
pub struct AvisoFin {
    pub canal: Arc<Canal>,
    pub lado: usize,
    pub marca: u64,
    pub via: Vec<Arc<core::sync::atomic::AtomicBool>>,
}

impl AvisoFin {
    /// Manda el aviso de `fin`. Si la cola está llena, se pierde: quien lo pidió puede preguntar con
    /// `proceso_esperar`.
    pub fn mandar(self, fin: Fin) {
        if self.via.iter().any(|r| r.load(core::sync::atomic::Ordering::Acquire)) {
            return;
        }
        let (clase, codigo) = fin.valores();
        let mut datos = Vec::new();
        if datos.try_reserve(16).is_err() {
            return;
        }
        datos.extend_from_slice(&clase.to_le_bytes());
        datos.extend_from_slice(&codigo.to_le_bytes());
        let _ = self.canal.escribir(self.lado, Mensaje { datos, llaves: Vec::new(), marca: self.marca });
    }
}

/// Un objeto de memoria: está en `base`, que es quien toca las páginas (C37).
pub use crate::memoria::Memoria;

#[derive(Clone)]
pub struct Llave {
    pub objeto: Objeto,
    pub derechos: u32,
    /// La identidad que lleva (C41): la pone quien la duplica, una sola vez, y llega con cada mensaje que se escribe
    /// por ella. 0 es sin marca. Así un servidor sabe quién le habla sin fiarse de lo que diga el mensaje.
    pub marca: u64,
}

impl Llave {
    pub fn nueva(objeto: Objeto, derechos: u32) -> Self {
        Self { objeto, derechos, marca: 0 }
    }

    /// Como queda al llegar a su nuevo dueño: con `UNA_VEZ`, sin el derecho de transferir (S4).
    pub fn llegada(mut self) -> Self {
        if self.derechos & UNA_VEZ != 0 {
            self.derechos &= !(TRANSFERIR | UNA_VEZ);
        }
        self
    }
}

pub struct Mensaje {
    pub datos: Vec<u8>,
    pub llaves: Vec<Llave>,
    /// La marca de la llave por la que se escribió (C41); 0 si no tenía o lo escribió el kernel.
    pub marca: u64,
}

#[derive(Default)]
struct Lado {
    /// Mensajes que esperan a que este lado los lea.
    cola: VecDeque<Mensaje>,
    /// Hilo bloqueado leyendo en este lado.
    esperando: ColaEspera,
    cerrado: bool,
}


/// Un canal entre dos lados. Un solo cerrojo para los dos: así no hay orden de cerrojos que respetar y dos lectores
/// en los dos extremos no se esperan el uno al otro (auditoría, hallazgo 7).
pub struct Canal {
    lados: Cerrojo<[Lado; 2]>,
    /// Lo cobrado al grupo del proceso que lo creó (C42); se devuelve al soltarlo.
    _cargo: Option<crate::cupo::Cargo>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Cerrado,
    /// La cola del otro lado tiene ya `MAX_COLA` mensajes.
    Llena,
    SinMemoria,
    /// Venció el plazo de la lectura sin que llegara nada (K7).
    Plazo,
}

/// Soltar un canal suelta los mensajes de sus colas, y con ellos sus llaves, que pueden ser de otros canales con
/// más mensajes dentro. Hecho por recursión, una cadena de unas decenas de canales desbordaba la pila del kernel
/// (auditoría, hallazgo 3). Aquí se hace con una lista: cada canal que se queda sin dueños se vacía en ella, y lo
/// que hay dentro se suelta en el mismo bucle.
/// Un lado de un canal, como objeto (C40). Lo tienen las llaves de ese lado. Al soltarse el último `Arc`, sea porque
/// se cerró la llave, porque murió el proceso que la tenía o porque se perdió dentro de un mensaje, el lado se cierra:
/// el otro lado se entera (`E_CERRADO`) y los mensajes que esperaban a este lado, que ya nadie leerá, se sueltan.
pub struct Punta {
    /// Siempre `Some` salvo dentro de `soltar`, que lo saca para cerrar sin recursión.
    canal: Option<Arc<Canal>>,
    lado: usize,
}

impl Punta {
    pub fn canal(&self) -> &Arc<Canal> {
        self.canal.as_ref().expect("punta sin canal fuera de soltar")
    }

    pub fn lado(&self) -> usize {
        self.lado
    }
}

impl Drop for Punta {
    fn drop(&mut self) {
        if let Some(c) = self.canal.take() {
            let mut pendientes = Vec::new();
            cerrar_lado(c, self.lado, &mut pendientes);
            soltar(pendientes);
        }
    }
}

/// Cierra un lado y, si era el último dueño del canal, lo vacía. Lo que sale va a `pendientes`.
fn cerrar_lado(c: Arc<Canal>, lado: usize, pendientes: &mut Vec<Mensaje>) {
    pendientes.extend(c.cerrar_y_vaciar(lado));
    if let Ok(mut canal) = Arc::try_unwrap(c) {
        pendientes.extend(canal.vaciar());
    }
}

/// Suelta mensajes. Sus llaves pueden ser de lados de otros canales con más mensajes dentro, y así en cadena: por
/// recursión, una cadena larga desbordaba la pila del kernel (auditoría, hallazgo 3). Aquí va con una lista: cada lado
/// que se queda sin dueños se cierra y lo que contenía pasa a la lista.
fn soltar(mut pendientes: Vec<Mensaje>) {
    while let Some(m) = pendientes.pop() {
        let mut objetos: Vec<Objeto> = m.llaves.into_iter().map(|l| l.objeto).collect();
        while let Some(objeto) = objetos.pop() {
            match objeto {
                Objeto::Revocable(r) | Objeto::Revocador(r) => {
                    // Si nadie más tiene el intermediario, lo de dentro se suelta en este mismo bucle.
                    if let Ok(mut r) = Arc::try_unwrap(r) {
                        if let Some(o) = r.objeto.get_mut().take() {
                            objetos.push(o);
                        }
                    }
                }
                Objeto::Extremo(p) => {
                    if let Ok(mut p) = Arc::try_unwrap(p) {
                        if let Some(c) = p.canal.take() {
                            cerrar_lado(c, p.lado, &mut pendientes);
                        }
                    }
                }
                Objeto::Interrupcion(i) => {
                    if let Ok(mut i) = Arc::try_unwrap(i) {
                        if let Some(c) = i.quitar_destino() {
                            if let Ok(mut canal) = Arc::try_unwrap(c) {
                                pendientes.extend(canal.vaciar());
                            }
                        }
                    }
                }
                Objeto::Temporizador(t) => {
                    if let Ok(mut t) = Arc::try_unwrap(t) {
                        if let Some(c) = t.quitar_destino() {
                            if let Ok(mut canal) = Arc::try_unwrap(c) {
                                pendientes.extend(canal.vaciar());
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

impl Drop for Canal {
    fn drop(&mut self) {
        let mensajes = self.vaciar();
        soltar(mensajes);
    }
}

impl Canal {
    /// Un canal del kernel, que no se cobra a ningún grupo.
    pub fn nuevo() -> (Llave, Llave) {
        Self::con_cargo(None)
    }

    /// Un canal creado por un proceso: se cobra `COSTE_CANAL` a su grupo (C42). `None` si no cabe.
    pub fn nuevo_de(cupo: &Arc<crate::cupo::Cupo>) -> Option<(Llave, Llave)> {
        let (a, b) = Self::con_cargo(Some(cupo.cobrar(crate::cupo::COSTE_CANAL)?));
        // El grupo lo apunta para cerrarlo si lo matan (C44): así se deshacen los ciclos de varios canales.
        let Objeto::Extremo(p) = &a.objeto else { unreachable!() };
        if !cupo.apuntar_canal(p.canal()) {
            return None;
        }
        Some((a, b))
    }

    /// Cierra los dos lados y suelta todo lo que haya en las colas, aunque sigan vivas sus llaves (C44, al matar el
    /// grupo que lo creó). Quien lea o escriba después recibe `E_CERRADO`.
    pub fn cerrar_del_todo(&self) {
        let mut pendientes = self.cerrar_y_vaciar(0);
        pendientes.extend(self.cerrar_y_vaciar(1));
        soltar(pendientes);
    }

    fn con_cargo(cargo: Option<crate::cupo::Cargo>) -> (Llave, Llave) {
        let c = Arc::new(Canal { lados: Cerrojo::new([Lado::default(), Lado::default()]), _cargo: cargo });
        (
            Llave::nueva(Objeto::Extremo(Arc::new(Punta { canal: Some(c.clone()), lado: 0 })), TODOS),
            Llave::nueva(Objeto::Extremo(Arc::new(Punta { canal: Some(c), lado: 1 })), TODOS),
        )
    }

    /// Manda desde el lado `lado`: el mensaje va a la cola del otro. Si no puede (cerrado, cola llena o sin
    /// memoria), devuelve el mensaje para que quien manda recupere sus llaves.
    pub fn escribir(&self, lado: usize, m: Mensaje) -> Result<(), (Error, Mensaje)> {
        {
            let mut l = self.lados.tomar();
            let otro = &mut l[1 - lado];
            if otro.cerrado {
                return Err((Error::Cerrado, m));
            }
            if otro.cola.len() >= MAX_COLA {
                return Err((Error::Llena, m));
            }
            if otro.cola.try_reserve(1).is_err() {
                return Err((Error::SinMemoria, m));
            }
            otro.cola.push_back(m);
            // Con el cerrojo tomado: los que esperan siguen vivos mientras lo tengamos (auditoría de la fase 3, A2).
            otro.esperando.despertar_todos();
        };
        Ok(())
    }

    /// Lee en el lado `lado`, esperando si no hay nada.
    pub fn leer(&self, lado: usize) -> Result<Mensaje, Error> {
        self.leer_hasta(lado, 0)
    }

    /// Como `leer`, pero esperando como mucho hasta `vence` (cuentas del reloj; 0 es sin plazo): entonces
    /// `Error::Plazo` (K7).
    pub fn leer_hasta(&self, lado: usize, vence: u64) -> Result<Mensaje, Error> {
        // Con las IRQ enmascaradas desde antes de tomar el cerrojo: se suelta dentro del planificador al bloquearse,
        // y ahí no deben abrirse (cerrojo.rs).
        let estado = crate::cerrojo::enmascarar_irq();
        let r = self.leer_enmascarado(lado, vence);
        crate::cerrojo::restaurar_irq(estado);
        r
    }

    fn leer_enmascarado(&self, lado: usize, vence: u64) -> Result<Mensaje, Error> {
        loop {
            let mut l = self.lados.tomar();
            // Si lo despertaron para matarlo (C39), nadie lo quitó de la cola: se quita él, para que el canal no guarde
            // un hilo que va a morir.
            l[lado].esperando.quitarme();
            if planificador::debe_morir() {
                return Err(Error::Cerrado);
            }
            if let Some(m) = l[lado].cola.pop_front() {
                return Ok(m);
            }
            if l[1 - lado].cerrado {
                return Err(Error::Cerrado);
            }
            // Sin plazo, ni se mira el reloj: es el camino de cada ida y vuelta.
            let ahora = if vence == 0 { 0 } else { crate::reloj::ahora() };
            if vence != 0 && ahora >= vence {
                return Err(Error::Plazo);
            }
            if !l[lado].esperando.apuntarme() {
                return Err(Error::SinMemoria);
            }
            // El cerrojo se suelta con el hilo ya bloqueado: así quien escriba no puede despertarlo antes. Con plazo,
            // despierta solo al vencer y la vuelta siguiente lo ve.
            if vence == 0 {
                planificador::bloquear_soltando(l);
            } else {
                let us = ((vence - ahora) as u128 * 1_000_000 / crate::reloj::frecuencia().max(1) as u128) as u64;
                planificador::bloquear_soltando_hasta(l, us.max(1));
            }
        }
    }

    /// Lee en el lado `lado` sin esperar (para las pruebas del kernel).
    #[cfg(feature = "pruebas")]
    pub fn intentar_leer(&self, lado: usize) -> Option<Mensaje> {
        self.lados.tomar()[lado].cola.pop_front()
    }

    /// Devuelve al principio de la cola de `lado` un mensaje que se leyó pero no se pudo entregar (C31).
    pub fn devolver(&self, lado: usize, m: Mensaje) {
        self.lados.tomar()[lado].cola.push_front(m);
    }

    /// Cierra el lado `lado`: el otro se entera, y los mensajes que esperaban a este lado se devuelven para soltarlos
    /// fuera del cerrojo.
    fn cerrar_y_vaciar(&self, lado: usize) -> Vec<Mensaje> {
        let mut l = self.lados.tomar();
        l[lado].cerrado = true;
        l[1 - lado].esperando.despertar_todos();
        core::mem::take(&mut l[lado].cola).into()
    }

    /// Saca todos los mensajes de las dos colas (cuando ya nadie más tiene el canal).
    fn vaciar(&mut self) -> Vec<Mensaje> {
        let mut v = Vec::new();
        for lado in self.lados.get_mut().iter_mut() {
            v.extend(lado.cola.drain(..));
        }
        v
    }
}

/// La tabla de llaves de un proceso. La llave 0 no existe nunca.
#[derive(Default)]
pub struct TablaLlaves {
    llaves: Vec<Option<Llave>>,
    /// Huecos vacíos dentro de `llaves` (sin contar el 0), y por debajo de cuál no hay ninguno (K2): ni `huecos` ni
    /// `instalar` recorren la tabla entera en cada mensaje.
    libres: usize,
    primero: usize,
    /// Los huecos de las llaves que están saliendo en un mensaje o hacia un proceso nuevo: vacíos, pero de nadie más hasta
    /// saber si salen (`apartar`). Sin esto, otro hilo se quedaba con el número y, al no poder mandarse, la llave se perdía.
    apartados: Vec<u32>,
}

impl TablaLlaves {
    /// Pone la llave en el primer hueco libre y devuelve su número. Si la tabla está llena (`MAX_TABLA`) o no hay
    /// memoria para crecer, devuelve la llave.
    pub fn instalar(&mut self, l: Llave) -> Result<u32, Llave> {
        if self.llaves.is_empty() {
            if !self.crecer(1) {
                return Err(l);
            }
            self.llaves.push(None);
        }
        if self.libres > 0 {
            let desde = self.primero.max(1);
            let apartados = &self.apartados;
            let libre = |(i, x): (usize, &Option<Llave>)| x.is_none() && !apartados.contains(&((desde + i) as u32));
            if let Some(i) = self.llaves[desde..].iter().enumerate().position(libre) {
                let i = desde + i;
                self.llaves[i] = Some(l);
                self.libres -= 1;
                self.primero = i + 1;
                return Ok(i as u32);
            }
        }
        if self.llaves.len() > MAX_TABLA || !self.crecer(1) {
            return Err(l);
        }
        self.llaves.push(Some(l));
        Ok((self.llaves.len() - 1) as u32)
    }

    /// Reserva memoria para `n` llaves más, para que `instalar` no tenga que pedirla. Falso si no hay.
    pub fn reservar(&mut self, n: usize) -> bool {
        self.crecer(n)
    }

    /// Sitio para `n` más. Crece al doble, pero nunca pasa de `MAX_TABLA + 1` (la llave 0 y las demás): así la tabla
    /// llena ocupa lo que se cobra (`cupo::TABLA_LLENA`, S1) y no el doble.
    fn crecer(&mut self, n: usize) -> bool {
        let falta = self.llaves.len() + n;
        if falta <= self.llaves.capacity() {
            return true;
        }
        let nueva = falta.max((self.llaves.capacity() * 2).min(MAX_TABLA + 1)).max(4);
        self.llaves.try_reserve_exact(nueva - self.llaves.len()).is_ok()
    }

    /// Los bytes que ocupa ahora (para las pruebas de S1).
    pub fn bytes(&self) -> usize {
        self.llaves.capacity() * core::mem::size_of::<Option<Llave>>()
    }

    /// Cuántas llaves caben todavía sin pasar de `MAX_TABLA`.
    pub fn huecos(&self) -> usize {
        self.libres + (MAX_TABLA + 1).saturating_sub(self.llaves.len().max(1))
    }

    /// La llave `h` lista para usarse: si es revocable, con el objeto de detrás (y `None` si está revocada).
    pub fn ver(&self, h: u32) -> Option<Llave> {
        let mut l = self.ver_crudo(h)?;
        while let Objeto::Revocable(r) = &l.objeto {
            let dentro = r.objeto.tomar().clone()?;
            l.objeto = dentro;
        }
        Some(l)
    }

    /// Como `ver`, y además los intermediarios por los que pasa (C45), de fuera a dentro.
    pub fn ver_con_intermediarios(&self, h: u32) -> Option<(Llave, Vec<Arc<Revocable>>)> {
        let mut l = self.ver_crudo(h)?;
        let mut por = Vec::new();
        while let Objeto::Revocable(r) = &l.objeto {
            let r = r.clone();
            let dentro = r.objeto.tomar().clone()?;
            por.push(r);
            l.objeto = dentro;
        }
        Some((l, por))
    }

    /// La llave `h` tal cual, con su intermediario si es revocable (para duplicarla o hacerla revocable otra vez).
    pub fn ver_crudo(&self, h: u32) -> Option<Llave> {
        self.llaves.get(h as usize).and_then(|x| x.clone())
    }

    /// Cuántas llaves de la tabla son el objeto de memoria `m` sin intermediario (globo, llamada 55: así se sabe si
    /// alguien más lo tiene).
    pub fn cuantas_de_memoria(&self, m: &Arc<Memoria>) -> usize {
        self.llaves.iter().flatten().filter(|l| matches!(&l.objeto, Objeto::Memoria(o) if Arc::ptr_eq(o, m))).count()
    }

    pub fn quitar(&mut self, h: u32) -> Option<Llave> {
        let l = self.llaves.get_mut(h as usize).and_then(|x| x.take());
        if l.is_some() {
            self.libres += 1;
            self.primero = self.primero.min(h as usize);
        }
        l
    }

    /// La llave `h` como queda al llegar a este proceso (`Llave::llegada`, S4).
    pub fn llegada(&mut self, h: u32) {
        if let Some(Some(l)) = self.llaves.get_mut(h as usize) {
            if l.derechos & UNA_VEZ != 0 {
                l.derechos &= !(TRANSFERIR | UNA_VEZ);
            }
        }
    }

    /// Sitio para apartar `n` huecos más. Falso si no hay memoria.
    pub fn reservar_apartados(&mut self, n: usize) -> bool {
        self.apartados.try_reserve(n).is_ok()
    }

    /// Saca la llave `h` para mandarla. Su hueco queda apartado hasta `reponer` (no salió) o `soltar_apartado` (salió). Antes,
    /// `reservar_apartados`.
    pub fn apartar(&mut self, h: u32) -> Option<Llave> {
        let l = self.llaves.get_mut(h as usize).and_then(|x| x.take())?;
        self.apartados.push(h);
        Some(l)
    }

    /// Falso si `h` no estaba apartado.
    fn ya_no_apartado(&mut self, h: u32) -> bool {
        let i = self.apartados.iter().position(|&x| x == h);
        i.map(|i| self.apartados.swap_remove(i)).is_some()
    }

    /// La llave salió: su hueco queda libre.
    pub fn soltar_apartado(&mut self, h: u32) {
        if self.ya_no_apartado(h) {
            self.libres += 1;
            self.primero = self.primero.min(h as usize);
        }
    }

    /// La llave no salió: vuelve al hueco `h`, que `apartar` guardó.
    pub fn reponer(&mut self, h: u32, l: Llave) {
        if self.ya_no_apartado(h) {
            self.llaves[h as usize] = Some(l);
        }
    }
}

/// Un proceso: su espacio de direcciones y su tabla de llaves.
pub struct Proceso {
    pub ttbr0: u64,
    /// Orden de bytes de sus datos en EL0 (SCTLR_EL1.E0E). Lo nativo de DashOS es little-endian; la caja Amiga y
    /// sus bibliotecas, big-endian como el 68k (decisión del usuario, 03/11/2026).
    pub big_endian: bool,
    pub espacio: Cerrojo<crate::espacio::Espacio>,
    /// x86 (X6): los puertos de E/S que puede usar (`puertos_permitir`); el cambio de hilo los pone en la TSS.
    #[cfg(target_arch = "x86_64")]
    pub puertos: crate::excepciones::Puertos,
    pub llaves: Cerrojo<TablaLlaves>,
    /// Su grupo (C42): a él se cobra lo que crea.
    pub cupo: Arc<crate::cupo::Cupo>,
    /// Lo que cuesta el proceso en sí (`COSTE_PROCESO`).
    pub _cargo: crate::cupo::Cargo,
    /// Sus hilos y cómo acabó (C39). Lo comparte con las llaves de proceso que lo nombran.
    pub control: Arc<Control>,
    /// Qué es cada llave con que nació, si quien lo lanzó lo dijo (llamada 12 con `CON_NOMBRES`): `NOMBRE_LLAVE` bytes
    /// por llave, en su orden (la primera es la de la llave 1). El kernel no los mira: los devuelve la llamada 56.
    pub nombres: NombresLlaves,
}

/// Lo que mide el nombre de una llave de nacimiento (relleno con ceros).
pub const NOMBRE_LLAVE: usize = 16;

/// Los nombres de las llaves con que nace un proceso: cuántos y sus bytes.
#[derive(Clone, Copy)]
pub struct NombresLlaves {
    pub cuantos: u8,
    pub bytes: [u8; NOMBRE_LLAVE * MAX_LLAVES],
}

impl NombresLlaves {
    pub const NINGUNO: Self = Self { cuantos: 0, bytes: [0; NOMBRE_LLAVE * MAX_LLAVES] };

    /// De `bytes` (un múltiplo de `NOMBRE_LLAVE`, como mucho `MAX_LLAVES` nombres); lo que sobre no se guarda.
    pub fn de(bytes: &[u8]) -> Self {
        let mut n = Self::NINGUNO;
        let largo = (bytes.len() / NOMBRE_LLAVE).min(MAX_LLAVES) * NOMBRE_LLAVE;
        n.bytes[..largo].copy_from_slice(&bytes[..largo]);
        n.cuantos = (largo / NOMBRE_LLAVE) as u8;
        n
    }

    pub fn datos(&self) -> &[u8] {
        &self.bytes[..self.cuantos as usize * NOMBRE_LLAVE]
    }
}

/// El proceso del hilo actual, si lo hay.
pub fn proceso_actual() -> Option<Arc<Proceso>> {
    planificador::proceso_actual_arc()
}
