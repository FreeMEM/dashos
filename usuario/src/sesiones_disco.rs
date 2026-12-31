//! Lo que `sesiones` guarda en el disco con clientes suyos del servicio de archivos aparte del de siempre: el registro
//! común (`State:Logs/`, `dashos::registro`) y los permisos concedidos (`Home:Prefs/Permissions/` de cada persona y
//! `State:Prefs/Permissions/` para los programas del sistema, `dashos::permisos_texto`).
//!
//! Cada cliente nace con un alta que `sesiones` manda sin marca (como a lo que lanza), con su usuario (el de `sesiones`)
//! y una raíz con `HUECO_SUYO`: el cajón se crea si falta, suyo, y si ya está y no es suyo no se le da. Así nadie
//! cambia el cajón de sitio y pone otro con lo que quiera. El del registro vive siempre; el de los permisos de una
//! persona, lo que dura leer o escribir (si se quedara, su volumen no se podría cerrar al salir).

use dashos::permisos_texto as pt;
use dashos::protocolo::archivos as a;
use dashos::registro as r;

/// Lo que se espera al servicio de archivos, menos en lo que no se puede dejar a medias (`orden_entera`).
const PLAZO_US: u64 = 5_000_000;

/// Un cliente del servicio de archivos con su propia marca.
pub struct Cliente {
    escribir: u32,
    lectura: u32,
    va: usize,
    tam: usize,
    marca: u64,
    /// La llave de la ventana que dio el servicio (0 si no llegó): se suelta al cerrar. Antes se quedaba en la tabla de
    /// llaves de `sesiones`, una por cada cliente abierto (S53, fase 3: con `CATALOGO_DELANTE` la llenaba).
    memoria: u32,
    /// Una orden venció su plazo y el servicio aún debe su respuesta (clave-perdida).
    debe: core::cell::Cell<bool>,
}

impl Cliente {
    /// Da de alta (por `altas`, la llave sin marca del servicio) a `marca`, del usuario `uid`, con la raíz 0 en `raiz0`
    /// del disco (tiene que existir) y, en el hueco 1, el cajón `cam` del volumen `vol` (vacío: el disco), creado si
    /// falta; y abre su sesión, con la ventana en `va`.
    pub fn abrir(altas: u32, marca: u64, uid: u32, raiz0: &[u8], vol: &[u8], cam: &[u8], va: usize) -> Option<Cliente> {
        let c = Self::alta(altas, marca, uid, raiz0, 1 | a::HUECO_SUYO, 6, vol, cam, va)?;
        // Y la raíz 1 tiene que estar, y ser suya: si el cajón no se pudo crear o es de otro, el alta no la dio.
        if !c.es_suyo(1) {
            c.cerrar(altas);
            return None;
        }
        Some(c)
    }

    /// S49: un cliente que lee como la persona `uid` (no como `sesiones`) su cajón `cam` del volumen `vol`, que tiene que
    /// estar: para lo que ella escribe, como las asignaciones de su `Home:Packages`. Solo para leer.
    pub fn abrir_para_leer(altas: u32, marca: u64, uid: u32, vol: &[u8], cam: &[u8], va: usize) -> Option<Cliente> {
        Self::alta(altas, marca, uid, b"State", 1, 4, vol, cam, va)
    }

    #[allow(clippy::too_many_arguments)]
    fn alta(altas: u32, marca: u64, uid: u32, raiz0: &[u8], hueco: u8, derechos: u8, vol: &[u8], cam: &[u8], va: usize) -> Option<Cliente> {
        let mut m = [0u8; 256];
        if raiz0.len() > 64 || vol.len() > 16 || cam.len() > 100 {
            return None;
        }
        m[0..4].copy_from_slice(&a::ALTA.to_le_bytes());
        m[8..16].copy_from_slice(&marca.to_le_bytes());
        m[16..20].copy_from_slice(&uid.to_le_bytes());
        m[20..24].copy_from_slice(&uid.to_le_bytes());
        m[24..28].copy_from_slice(&(raiz0.len() as u32).to_le_bytes());
        let mut o = a::CABECERA;
        m[o..o + raiz0.len()].copy_from_slice(raiz0);
        o += raiz0.len();
        m[o..o + 4].copy_from_slice(&[hueco, derechos, vol.len() as u8, cam.len() as u8]);
        o += 4;
        m[o..o + vol.len()].copy_from_slice(vol);
        o += vol.len();
        m[o..o + cam.len()].copy_from_slice(cam);
        o += cam.len();
        if dashos::canal_escribir(altas, &m[..o], &[]) != 0 {
            return None;
        }
        let escribir = u32::try_from(dashos::llave_duplicar(altas, dashos::ESCRIBIR | dashos::TRANSFERIR, marca)).ok()?;
        let (lectura, suyo) = dashos::canal_crear();
        let mut p = [0u8; a::CABECERA];
        p[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        let mut rr = [0u8; 32];
        let mut ll = [0u32; 1];
        let mut memoria = 0;
        let bien = dashos::canal_escribir(escribir, &p, &[suyo]) == 0 && {
            let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut rr, &mut ll, PLAZO_US);
            if k == 1 {
                memoria = ll[0];
            }
            n == 32 && k == 1 && i32::from_le_bytes(rr[0..4].try_into().unwrap()) == a::BIEN && dashos::memoria_proyectar(ll[0], va, true) == 0
        };
        let c = Cliente { escribir, lectura, va, tam: (u64::from_le_bytes(rr[8..16].try_into().unwrap()) as usize).clamp(4096, a::VENTANA_MAX), marca, memoria, debe: core::cell::Cell::new(false) };
        if !bien {
            c.cerrar(altas);
            return None;
        }
        Some(c)
    }

    /// Rama `cuentas`: un cliente sin la raíz de su cajón (la 1), con su usuario y sus derechos (`D_ADMINISTRAR`): para
    /// hacer el volumen de una cuenta nueva, que nace de su persona desde la raíz (R6). La raíz 0 en `raiz0`.
    pub fn abrir_como(altas: u32, marca: u64, uid: u32, derechos: u32, raiz0: &[u8], va: usize) -> Option<Cliente> {
        let mut m = [0u8; 256];
        if raiz0.len() > 64 {
            return None;
        }
        m[0..4].copy_from_slice(&a::ALTA.to_le_bytes());
        m[4..8].copy_from_slice(&derechos.to_le_bytes());
        m[8..16].copy_from_slice(&marca.to_le_bytes());
        m[16..20].copy_from_slice(&uid.to_le_bytes());
        m[20..24].copy_from_slice(&uid.to_le_bytes());
        m[24..28].copy_from_slice(&(raiz0.len() as u32).to_le_bytes());
        m[a::CABECERA..a::CABECERA + raiz0.len()].copy_from_slice(raiz0);
        if dashos::canal_escribir(altas, &m[..a::CABECERA + raiz0.len()], &[]) != 0 {
            return None;
        }
        let escribir = u32::try_from(dashos::llave_duplicar(altas, dashos::ESCRIBIR | dashos::TRANSFERIR, marca)).ok()?;
        let (lectura, suyo) = dashos::canal_crear();
        let mut p = [0u8; a::CABECERA];
        p[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        let mut rr = [0u8; 32];
        let mut ll = [0u32; 1];
        let mut memoria = 0;
        let bien = dashos::canal_escribir(escribir, &p, &[suyo]) == 0 && {
            let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut rr, &mut ll, PLAZO_US);
            if k == 1 {
                memoria = ll[0];
            }
            n == 32 && k == 1 && i32::from_le_bytes(rr[0..4].try_into().unwrap()) == a::BIEN && dashos::memoria_proyectar(ll[0], va, true) == 0
        };
        let c = Cliente { escribir, lectura, va, tam: (u64::from_le_bytes(rr[8..16].try_into().unwrap()) as usize).clamp(4096, a::VENTANA_MAX), marca, memoria, debe: core::cell::Cell::new(false) };
        if !bien {
            c.cerrar(altas);
            return None;
        }
        Some(c)
    }

    /// Una orden: (estado, asa, a, b) de la respuesta. Si no llega en `PLAZO_US`, error; el servicio la hará igual.
    pub fn orden(&self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> (i32, u32, u64, u64) {
        self.orden_en(Some(PLAZO_US), orden, asa, x, y, nombre)
    }

    /// clave-perdida: una orden de la que hay que saber cómo acabó: la contraseña nueva gasta el código de recuperación y
    /// da otro. Con plazo, `sesiones` decía que no, el cambio se hacía igual y el código nuevo se perdía. Se espera lo que
    /// haga falta; si el servicio se cae, su canal se cierra y es un error.
    fn orden_entera(&self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> (i32, u32, u64, u64) {
        self.orden_en(None, orden, asa, x, y, nombre)
    }

    /// La respuesta que toca, en `plazo` (sin él, cuando llegue).
    fn respuesta(&self, plazo: Option<u64>) -> Option<[u8; 32]> {
        let mut rr = [0u8; 32];
        let n = match plazo {
            Some(us) => dashos::canal_leer_plazo(self.lectura, &mut rr, &mut [], us).0,
            None => dashos::canal_leer(self.lectura, &mut rr, &mut []).0,
        };
        self.debe.set(n == dashos::E_PLAZO);
        (n == 32).then_some(rr)
    }

    /// Si el servicio debe la respuesta de una orden que venció su plazo, la espera (como mucho otro plazo) y la tira: si
    /// no, se tomaría por la de la siguiente. Con `false`, la sigue debiendo.
    fn al_dia(&self) -> bool {
        if self.debe.get() {
            self.respuesta(Some(PLAZO_US));
        }
        !self.debe.get()
    }

    fn orden_en(&self, plazo: Option<u64>, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> (i32, u32, u64, u64) {
        if !self.al_dia() {
            return (a::ERROR_DEL_DISCO, 0, 0, 0);
        }
        let mut p = [0u8; 256];
        let largo = nombre.len().min(256 - a::CABECERA);
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[8..16].copy_from_slice(&x.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(largo as u32).to_le_bytes());
        p[32..32 + largo].copy_from_slice(&nombre[..largo]);
        if dashos::canal_escribir(self.escribir, &p[..32 + largo], &[]) != 0 {
            return (a::ERROR_DEL_DISCO, 0, 0, 0);
        }
        let Some(rr) = self.respuesta(plazo) else { return (a::ERROR_DEL_DISCO, 0, 0, 0) };
        let u = |i: usize| u64::from_le_bytes(rr[i..i + 8].try_into().unwrap());
        (i32::from_le_bytes(rr[0..4].try_into().unwrap()), u32::from_le_bytes(rr[4..8].try_into().unwrap()), u(8), u(16))
    }

    /// La ventana. Nada si el servicio aún debe una respuesta: puede estar usándola.
    #[allow(clippy::mut_from_ref)]
    pub fn ventana(&self) -> Option<&mut [u8]> {
        // SAFETY: la ventana del servicio, proyectada en `abrir` con ese tamaño; solo la usa el hilo principal de
        // `sesiones`, y una sola vez a la vez (cada cliente tiene su dirección).
        self.al_dia().then(|| unsafe { core::slice::from_raw_parts_mut(self.va as *mut u8, self.tam) })
    }

    /// Si lo de `asa` es de este cliente (su usuario es el dueño): lo que no, no se toma por suyo.
    pub fn es_suyo(&self, asa: u32) -> bool {
        let (e, _, dueno, _) = self.orden(a::DUENO, asa, 0, 0, b"");
        // DUENO da el dueño en a: tiene que ser el usuario con que se dio de alta este cliente, el de `sesiones`.
        e == a::BIEN && dueno == SESIONES_UID as u64
    }

    /// Fuera: la baja en el servicio (suelta sus asas y raíces) y sus llaves.
    pub fn cerrar(self, altas: u32) {
        let mut b = [0u8; a::CABECERA];
        b[0..4].copy_from_slice(&a::BAJA.to_le_bytes());
        b[8..16].copy_from_slice(&self.marca.to_le_bytes());
        dashos::canal_escribir(altas, &b, &[]);
        dashos::memoria_quitar(self.va);
        if self.memoria != 0 {
            dashos::cerrar(self.memoria);
        }
        dashos::cerrar(self.escribir);
        dashos::cerrar(self.lectura);
    }
}

/// El usuario de `sesiones` (S6b: el 1, como lo da `inicio`): el dueño de lo que escribe.
pub const SESIONES_UID: u32 = 1;

/// Un texto con formato en un búfer fijo (`sesiones` no tiene montón). Lo que no cabe se pierde.
pub struct Texto<const N: usize> {
    pub b: [u8; N],
    pub n: usize,
}

impl<const N: usize> Texto<N> {
    pub fn nuevo() -> Self {
        Self { b: [0; N], n: 0 }
    }

    pub fn de(args: core::fmt::Arguments) -> Self {
        let mut t = Self::nuevo();
        let _ = core::fmt::Write::write_fmt(&mut t, args);
        t
    }

    pub fn bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }
}

impl<const N: usize> core::fmt::Write for Texto<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let k = s.len().min(N - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

/// El nombre con que sale el usuario `uid` en el registro: el de su cuenta (`cuenta`, si tiene), `sistema` si no es una
/// persona, o su número.
pub fn usuario(uid: u32, cuenta: Option<&str>, primera_persona: u32) -> Texto<16> {
    match cuenta {
        Some(c) => Texto::de(format_args!("{}", c)),
        None if uid < primera_persona => Texto::de(format_args!("{}", r::DEL_SISTEMA)),
        None => Texto::de(format_args!("{}", uid)),
    }
}

/// La marca del cliente del registro (ningún programa tiene una así: las suyas son su número).
const MARCA_REGISTRO: u64 = 0x7265_6700_0000_0001;
/// Dónde ve su ventana el cliente del registro, y donde se copia lo que se da a leer.
const VA_REGISTRO: usize = 0x50_0000_0000;
const VA_LEER: usize = 0x54_0000_0000;

/// El registro común en el disco: un cliente propio con su cajón (`State/Logs`, de `sesiones`, 0700) y, por cada
/// fichero, su asa, lo que mide y cuántas veces ha rotado.
pub struct Registro {
    c: Option<Cliente>,
    /// La llave sin marca del servicio de archivos, para volver a dar de alta al cliente.
    altas: u32,
    f: [(u32, u64, u32); r::FICHEROS.len()],
    /// Líneas que no llegaron al disco (sin cliente o con un fallo), para decirlo.
    pub perdidas: u64,
}

impl Registro {
    pub const fn sin_disco() -> Registro {
        Registro { c: None, altas: 0, f: [(0, 0, 0); r::FICHEROS.len()], perdidas: 0 }
    }

    /// Abre (o crea) el cajón y sus ficheros. `altas`: la llave sin marca del servicio de archivos.
    pub fn abrir(&mut self, altas: u32) -> Result<(), i32> {
        self.altas = altas;
        let raiz0 = r::CAJON.rsplit_once('/').map_or("", |x| x.0);
        let c = Cliente::abrir(altas, MARCA_REGISTRO, SESIONES_UID, raiz0.as_bytes(), b"", r::CAJON.as_bytes(), VA_REGISTRO).ok_or(-1)?;
        // Solo de `sesiones`: ni el dueño del resto del disco lo lista (cada uno lee lo suyo por `sesiones`).
        let (e, ..) = c.orden(a::PROTEGER, 1, 0, 0o700, b"");
        if e != a::BIEN {
            c.cerrar(altas);
            return Err(e);
        }
        self.c = Some(c);
        for i in 0..r::FICHEROS.len() {
            self.abrir_fichero(i)?;
        }
        Ok(())
    }

    /// Otra vez de cero: volver a una instantánea del disco suelta las asas de todos y las raíces que no son la de un
    /// volumen (la del cajón del registro, también): sin esto, no se escribía ni se leía nada más. Lo que se apuntó
    /// después de la instantánea se pierde con ella (es lo que hace volver).
    fn reabrir(&mut self) -> bool {
        if let Some(c) = self.c.take() {
            c.cerrar(self.altas);
        }
        self.altas != 0 && self.abrir(self.altas).is_ok()
    }

    fn abrir_fichero(&mut self, i: usize) -> Result<(), i32> {
        let c = self.c.as_ref().ok_or(-1)?;
        let nombre = r::FICHEROS[i].as_bytes();
        let (e, asa, tam, _) = c.orden(a::BUSCAR, 1, 0, 0, nombre);
        let (asa, tam) = if e == a::BIEN && c.es_suyo(asa) {
            (asa, tam)
        } else {
            if e == a::BIEN {
                // No es de `sesiones` (no debería pasar: el cajón sí lo es): fuera, y uno nuevo.
                c.orden(a::CERRAR, asa, 0, 0, b"");
                c.orden(a::BORRAR, 1, 0, 0, nombre);
            }
            let (e, asa, ..) = c.orden(a::CREAR, 1, a::FICHERO as u64, 0, nombre);
            if e != a::BIEN {
                return Err(e);
            }
            (asa, 0)
        };
        self.f[i].0 = asa;
        self.f[i].1 = tam;
        Ok(())
    }

    /// Añade una línea ya hecha (`dashos::registro::linea`) al fichero `i`: al final, y si pasa del tope, el de ahora
    /// pasa a `.1` y se empieza otro.
    pub fn anadir(&mut self, i: usize, linea: &[u8]) {
        if i >= r::FICHEROS.len() || linea.is_empty() {
            return;
        }
        for intento in 0..2 {
            if self.c.is_none() {
                self.perdidas += 1;
                return;
            }
            if r::rota_en(r::tope(i), self.f[i].1, linea.len()) {
                self.rotar(i);
            }
            let c = self.c.as_ref().unwrap();
            let (asa, tam, _) = self.f[i];
            let (e, _, escrito, _) = match c.ventana() {
                Some(v) => {
                    v[..linea.len()].copy_from_slice(linea);
                    c.orden(a::ESCRIBIR, asa, tam, linea.len() as u64, b"")
                }
                None => (a::ERROR_DEL_DISCO, 0, 0, 0),
            };
            if e == a::BIEN && escrito == linea.len() as u64 {
                self.f[i].1 += escrito;
                return;
            }
            // Se perdió la asa (volvieron a una instantánea del disco, que suelta las de todos): se abre otra vez, y si
            // no se puede (también se perdió la raíz del cajón), el cliente entero.
            if intento == 0 && (self.abrir_fichero(i).is_ok() || self.reabrir()) {
                continue;
            }
            self.perdidas += 1;
            return;
        }
    }

    fn rotar(&mut self, i: usize) {
        let Some(c) = self.c.as_ref() else { return };
        let nombre = r::FICHEROS[i].as_bytes();
        let mut viejo = [0u8; 32];
        let n = nombre.len();
        viejo[..n].copy_from_slice(nombre);
        viejo[n..n + 2].copy_from_slice(b".1");
        c.orden(a::CERRAR, self.f[i].0, 0, 0, b"");
        c.orden(a::BORRAR, 1, 0, 0, &viejo[..n + 2]);
        let mut doble = [0u8; 64];
        doble[..n].copy_from_slice(nombre);
        doble[n + 1..2 * n + 1].copy_from_slice(nombre);
        doble[2 * n + 1..2 * n + 3].copy_from_slice(b".1");
        c.orden(a::RENOMBRAR, 1, 0, 1, &doble[..2 * n + 3]);
        self.f[i].2 = self.f[i].2.wrapping_add(1);
        let (e, asa, ..) = c.orden(a::CREAR, 1, a::FICHERO as u64, 0, nombre);
        self.f[i].0 = if e == a::BIEN { asa } else { 0 };
        self.f[i].1 = 0;
    }

    /// Lo que puede leer `lector` (el nombre de su cuenta; vacío si no es una persona; con `todo`, lo de todos) del
    /// fichero `i`: con `parte` 0, el de ahora, y con 1, el `.1`, desde el byte `desde`. Devuelve (estado, hasta qué
    /// byte del fichero llegó, cuántas veces ha rotado, una llave de memoria solo para leer con las líneas que ve y
    /// cuánto miden). Si `desde` pasa del final (rotó entre medias), desde el principio.
    pub fn leer(&mut self, i: usize, parte: u32, desde: u64, lector: &str, todo: bool) -> (i32, u64, u32, u32, usize) {
        let r_ = self.leer_una_vez(i, parte, desde, lector, todo);
        // Se perdió la asa (volvieron a una instantánea del disco): se abre otra vez y se lee de nuevo.
        if r_.0 == a::ASA_MALA && ((parte == 0 && self.abrir_fichero(i).is_ok()) || self.reabrir()) {
            let r2 = self.leer_una_vez(i, parte, desde, lector, todo);
            if r2.0 != a::ASA_MALA || !self.reabrir() {
                return r2;
            }
            return self.leer_una_vez(i, parte, desde, lector, todo);
        }
        r_
    }

    fn leer_una_vez(&mut self, i: usize, parte: u32, desde: u64, lector: &str, todo: bool) -> (i32, u64, u32, u32, usize) {
        let Some(c) = self.c.as_ref() else { return (a::NO_EXISTE, 0, 0, 0, 0) };
        if i >= r::FICHEROS.len() || parte > 1 {
            return (a::MAL_FORMADO, 0, 0, 0, 0);
        }
        let generacion = self.f[i].2;
        let (asa, tam, propia) = if parte == 0 {
            (self.f[i].0, self.f[i].1, false)
        } else {
            let mut viejo = [0u8; 32];
            let n = r::FICHEROS[i].len();
            viejo[..n].copy_from_slice(r::FICHEROS[i].as_bytes());
            viejo[n..n + 2].copy_from_slice(b".1");
            let (e, asa, tam, _) = c.orden(a::BUSCAR, 1, 0, 0, &viejo[..n + 2]);
            if e != a::BIEN {
                return (a::BIEN, 0, generacion, 0, 0);
            }
            (asa, tam, true)
        };
        let desde = if desde > tam { 0 } else { desde };
        let cuanto = (tam - desde) as usize;
        let mut r_ = (a::BIEN, tam, generacion, 0, 0);
        if cuanto > 0 {
            r_ = match leer_a_memoria(c, asa, desde, cuanto) {
                Ok(m) => {
                    // SAFETY: el objeto de memoria recién proyectado en VA_LEER, de `cuanto` bytes como poco.
                    let v = unsafe { core::slice::from_raw_parts_mut(VA_LEER as *mut u8, cuanto) };
                    let largo = quedarse_con(i, v, lector, todo);
                    dashos::memoria_quitar(VA_LEER);
                    let solo_leer = dashos::llave_duplicar(m, dashos::LEER | dashos::TRANSFERIR, 0);
                    dashos::cerrar(m);
                    if solo_leer > 0 { (a::BIEN, tam, generacion, solo_leer as u32, largo) } else { (a::SIN_SITIO, 0, 0, 0, 0) }
                }
                Err(e) => (e, 0, 0, 0, 0),
            };
        }
        if propia {
            c.orden(a::CERRAR, asa, 0, 0, b"");
        }
        r_
    }
}

/// Lee `cuanto` bytes de `asa` desde `desde` a un objeto de memoria nuevo, proyectado en `VA_LEER`.
fn leer_a_memoria(c: &Cliente, asa: u32, desde: u64, cuanto: usize) -> Result<u32, i32> {
    let m = dashos::memoria_crear(cuanto);
    if (m as i32) <= 0 || dashos::memoria_proyectar(m, VA_LEER, true) != 0 {
        if (m as i32) > 0 {
            dashos::cerrar(m);
        }
        return Err(a::SIN_SITIO);
    }
    let mut hecho = 0;
    while hecho < cuanto {
        let (e, _, n, _) = c.orden(a::LEER, asa, desde + hecho as u64, (cuanto - hecho).min(c.tam) as u64, b"");
        if e != a::BIEN || n == 0 {
            dashos::memoria_quitar(VA_LEER);
            dashos::cerrar(m);
            return Err(if e != a::BIEN { e } else { a::ERROR_DEL_DISCO });
        }
        let n = (n as usize).min(cuanto - hecho);
        // SAFETY: la ventana tiene `n` bytes leídos, y `VA_LEER` `cuanto` proyectados para escribir.
        unsafe { core::ptr::copy_nonoverlapping(c.va as *const u8, (VA_LEER + hecho) as *mut u8, n) };
        hecho += n;
    }
    Ok(m)
}

/// Deja al principio de `v` solo las líneas enteras que ve `lector`, una tras otra; devuelve lo que miden.
pub fn quedarse_con(i: usize, v: &mut [u8], lector: &str, todo: bool) -> usize {
    let mut leo = 0;
    let mut escribo = 0;
    while leo < v.len() {
        let Some(fin) = v[leo..].iter().position(|&c| c == b'\n') else { break };
        let linea = leo..leo + fin + 1;
        let ve = core::str::from_utf8(&v[linea.clone()]).is_ok_and(|l| r::ve_en(i, lector, todo, l));
        if ve {
            v.copy_within(linea.clone(), escribo);
            escribo += linea.len();
        }
        leo = linea.end;
    }
    escribo
}

/// La marca del cliente de los permisos (uno a la vez, y solo mientras lee o escribe).
const MARCA_PERMISOS: u64 = 0x7065_7200_0000_0001;
const VA_PERMISOS: usize = 0x58_0000_0000;

/// Por qué no se pudo leer o escribir lo concedido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallo {
    /// El cajón no se pudo crear o no es de `sesiones` (no se le dio la raíz).
    Cajon,
    /// El fichero no es de `sesiones`: se ignora.
    Ajeno,
    /// El servicio dijo que no.
    Disco(i32),
}

/// Lee lo concedido del cajón `cam` del volumen `vol` (el de una persona, o vacío: el disco) y llama a `cada` con cada
/// línea que vale. Sin fichero, nada y bien. Un fichero que no es de `sesiones` no se lee.
pub fn leer_permisos(altas: u32, vol: &[u8], cam: &[u8], mut cada: impl FnMut(&[u8], &[u8], Option<u32>)) -> Result<usize, Fallo> {
    let c = Cliente::abrir(altas, MARCA_PERMISOS, SESIONES_UID, b"State", vol, cam, VA_PERMISOS).ok_or(Fallo::Cajon)?;
    let r_ = (|| {
        let (e, asa, tam, _) = c.orden(a::BUSCAR, 1, 0, 0, pt::FICHERO.as_bytes());
        if e == a::NO_EXISTE {
            return Ok(0);
        }
        if e != a::BIEN {
            return Err(Fallo::Disco(e));
        }
        let suyo = c.es_suyo(asa);
        let leido = if suyo { c.orden(a::LEER, asa, 0, (tam as usize).min(pt::MAX_FICHERO).min(c.tam) as u64, b"") } else { (a::BIEN, 0, 0, 0) };
        c.orden(a::CERRAR, asa, 0, 0, b"");
        if !suyo {
            return Err(Fallo::Ajeno);
        }
        if leido.0 != a::BIEN {
            return Err(Fallo::Disco(leido.0));
        }
        let texto = &c.ventana().ok_or(Fallo::Disco(a::ERROR_DEL_DISCO))?[..leido.2 as usize];
        let mut n = 0;
        for (p, s, u) in pt::lineas(texto) {
            cada(p, s, u);
            n += 1;
        }
        Ok(n)
    })();
    c.cerrar(altas);
    r_
}

const MARCA_PAQ_HOME: u64 = 0x7061_7100_0000_0001;

/// S49: lee el fichero `fichero` del cajón `cam` del volumen `vol` como la persona `uid` y llama a `cada` con lo que
/// tiene (hasta `max` bytes). Sin cajón o sin fichero, `Ok(false)`, sin llamar.
pub fn leer_de_persona(altas: u32, uid: u32, vol: &[u8], cam: &[u8], fichero: &[u8], max: usize, cada: impl FnOnce(&[u8])) -> Result<bool, Fallo> {
    let Some(c) = Cliente::abrir_para_leer(altas, MARCA_PAQ_HOME, uid, vol, cam, VA_PERMISOS) else { return Ok(false) };
    let r_ = (|| {
        let (e, asa, tam, _) = c.orden(a::BUSCAR, 1, 0, 0, fichero);
        if e == a::NO_EXISTE || e == a::ASA_MALA {
            return Ok(false);
        }
        if e != a::BIEN {
            return Err(Fallo::Disco(e));
        }
        let leido = c.orden(a::LEER, asa, 0, (tam as usize).min(max).min(c.tam) as u64, b"");
        c.orden(a::CERRAR, asa, 0, 0, b"");
        if leido.0 != a::BIEN {
            return Err(Fallo::Disco(leido.0));
        }
        cada(&c.ventana().ok_or(Fallo::Disco(a::ERROR_DEL_DISCO))?[..leido.2 as usize]);
        Ok(true)
    })();
    c.cerrar(altas);
    r_
}

/// Escribe entero el fichero de lo concedido en el cajón `cam` del volumen `vol`: la cabecera y las líneas que da
/// `lineas` (programa, permiso y, en el del sistema, el usuario).
pub fn guardar_permisos<'x>(altas: u32, vol: &[u8], cam: &[u8], lineas: impl Iterator<Item = (&'x [u8], &'x [u8], Option<u32>)>) -> Result<usize, Fallo> {
    let c = Cliente::abrir(altas, MARCA_PERMISOS, SESIONES_UID, b"State", vol, cam, VA_PERMISOS).ok_or(Fallo::Cajon)?;
    let r_ = (|| {
        let v = c.ventana().ok_or(Fallo::Disco(a::ERROR_DEL_DISCO))?;
        let cab = pt::CABECERA.as_bytes();
        v[..cab.len()].copy_from_slice(cab);
        let mut o = cab.len();
        let mut n = 0;
        for (p, s, u) in lineas {
            let k = pt::escribir_linea(p, s, u, &mut v[o..pt::MAX_FICHERO.min(c.tam)]);
            o += k;
            n += (k > 0) as usize;
        }
        let nombre = pt::FICHERO.as_bytes();
        let (e, asa, ..) = c.orden(a::BUSCAR, 1, 0, 0, nombre);
        let asa = match e {
            a::BIEN if c.es_suyo(asa) => {
                let (e, ..) = c.orden(a::TAMANO, asa, 0, 0, b"");
                if e != a::BIEN {
                    c.orden(a::CERRAR, asa, 0, 0, b"");
                    return Err(Fallo::Disco(e));
                }
                asa
            }
            a::BIEN | a::NO_EXISTE => {
                if e == a::BIEN {
                    // Uno que no es de `sesiones` en su cajón: fuera (el cajón sí es suyo).
                    c.orden(a::CERRAR, asa, 0, 0, b"");
                    c.orden(a::BORRAR, 1, 0, 0, nombre);
                }
                let (e, asa, ..) = c.orden(a::CREAR, 1, a::FICHERO as u64, 0, nombre);
                if e != a::BIEN {
                    return Err(Fallo::Disco(e));
                }
                asa
            }
            e => return Err(Fallo::Disco(e)),
        };
        let (e, _, escrito, _) = c.orden(a::ESCRIBIR, asa, 0, o as u64, b"");
        c.orden(a::CERRAR, asa, 0, 0, b"");
        if e != a::BIEN || escrito != o as u64 {
            return Err(Fallo::Disco(if e != a::BIEN { e } else { a::LLENO }));
        }
        Ok(n)
    })();
    c.cerrar(altas);
    r_
}

/// Rama `cuentas` (S6b): la marca del cliente de las cuentas (uno a la vez, solo mientras lee o escribe), y la del que
/// hace el volumen de una cuenta nueva.
const MARCA_CUENTAS: u64 = 0x6375_6500_0000_0001;
const MARCA_VOLUMEN: u64 = 0x6375_6500_0000_0002;
const VA_CUENTAS: usize = 0x60_0000_0000;
const VA_VOLUMEN: usize = 0x64_0000_0000;

/// Lee `State:Accounts/usuarios` y `grupos` en `usuarios` y `grupos` (que miden `cuentas::MAX_FICHERO` + 1, para ver si
/// pasan del tope). Da lo que se leyó de cada uno (0 si no está). Un fichero que no es de `sesiones` (puesto a mano)
/// no se lee: es `Fallo::Ajeno`, y no se lee el otro tampoco.
pub fn leer_cuentas(altas: u32, usuarios: &mut [u8], grupos: &mut [u8]) -> Result<(usize, usize), Fallo> {
    use dashos::cuentas as cu;
    let raiz0 = cu::CAJON.rsplit_once('/').map_or("", |x| x.0);
    let c = Cliente::abrir(altas, MARCA_CUENTAS, SESIONES_UID, raiz0.as_bytes(), b"", cu::CAJON.as_bytes(), VA_CUENTAS).ok_or(Fallo::Cajon)?;
    let r_ = (|| {
        let mut leidos = [0usize; 2];
        for (i, (nombre, sal)) in [(cu::USUARIOS, &mut *usuarios), (cu::GRUPOS, &mut *grupos)].into_iter().enumerate() {
            let (e, asa, tam, _) = c.orden(a::BUSCAR, 1, 0, 0, nombre.as_bytes());
            if e == a::NO_EXISTE {
                continue;
            }
            if e != a::BIEN {
                return Err(Fallo::Disco(e));
            }
            let suyo = c.es_suyo(asa);
            let cuanto = (tam as usize).min(sal.len()).min(c.tam);
            let leido = if suyo { c.orden(a::LEER, asa, 0, cuanto as u64, b"") } else { (a::BIEN, 0, 0, 0) };
            c.orden(a::CERRAR, asa, 0, 0, b"");
            if !suyo {
                return Err(Fallo::Ajeno);
            }
            if leido.0 != a::BIEN {
                return Err(Fallo::Disco(leido.0));
            }
            let n = (leido.2 as usize).min(cuanto);
            sal[..n].copy_from_slice(&c.ventana().ok_or(Fallo::Disco(a::ERROR_DEL_DISCO))?[..n]);
            leidos[i] = n;
        }
        Ok((leidos[0], leidos[1]))
    })();
    c.cerrar(altas);
    r_
}

/// Escribe entero el fichero `nombre` (`usuarios` o `grupos`) de `State:Accounts/` con `texto`, de una sola escritura
/// (una transacción del servicio de archivos): si lo nuevo es más corto que lo de antes, se rellena con un comentario
/// hasta su largo y después se recorta. Así un corte de luz deja lo de antes o lo nuevo entero, nunca lo nuevo con el
/// final de lo de antes (que podría devolver una línea borrada). El cajón 0755 y el fichero 0644: lo leen todos.
pub fn guardar_cuenta(altas: u32, nombre: &[u8], texto: &[u8]) -> Result<(), Fallo> {
    guardar_entero(altas, dashos::cuentas::CAJON, nombre, texto)
}

/// S56, paso 1a: como `guardar_cuenta`, en otro cajón del disco que sea de `sesiones` (`Prefs/Env-Archive/Sys`, para el
/// idioma y el teclado del sistema que se eligen al arrancar el pendrive; `Prefs`, para la zona de `Setting zone`).
pub fn guardar_sistema(altas: u32, cajon: &str, nombre: &[u8], texto: &[u8]) -> Result<(), Fallo> {
    guardar_entero(altas, cajon, nombre, texto)
}

/// S56, paso 1a: escribe entero un fichero de `sesiones` que ya está en un cajón que no es suyo (`Prefs/timezone`, de
/// `Setting zone`: `Prefs` es del sistema). Sin el fichero, o si no es de `sesiones`, no se escribe.
pub fn guardar_suyo(altas: u32, cajon: &str, nombre: &[u8], texto: &[u8]) -> Result<(), Fallo> {
    let c = Cliente::abrir_como(altas, MARCA_CUENTAS, SESIONES_UID, 0, cajon.as_bytes(), VA_CUENTAS).ok_or(Fallo::Cajon)?;
    let r_ = (|| {
        let (e, asa, _, _) = c.orden(a::BUSCAR, 0, 0, 0, nombre);
        if e != a::BIEN {
            return Err(Fallo::Disco(e));
        }
        if !c.es_suyo(asa) {
            c.orden(a::CERRAR, asa, 0, 0, b"");
            return Err(Fallo::Ajeno);
        }
        let v = c.ventana().ok_or(Fallo::Disco(a::ERROR_DEL_DISCO))?;
        if texto.len() > v.len() {
            c.orden(a::CERRAR, asa, 0, 0, b"");
            return Err(Fallo::Disco(a::SIN_SITIO));
        }
        v[..texto.len()].copy_from_slice(texto);
        let (e, _, escrito, _) = c.orden(a::ESCRIBIR, asa, 0, texto.len() as u64, b"");
        let recortado = if e == a::BIEN { c.orden(a::TAMANO, asa, texto.len() as u64, 0, b"").0 } else { a::BIEN };
        c.orden(a::CERRAR, asa, 0, 0, b"");
        c.orden(a::VACIAR, 0, 0, 0, b"");
        if e != a::BIEN || escrito != texto.len() as u64 {
            return Err(Fallo::Disco(if e != a::BIEN { e } else { a::LLENO }));
        }
        if recortado != a::BIEN {
            return Err(Fallo::Disco(recortado));
        }
        Ok(())
    })();
    c.cerrar(altas);
    r_
}

fn guardar_entero(altas: u32, cajon: &str, nombre: &[u8], texto: &[u8]) -> Result<(), Fallo> {
    let raiz0 = cajon.rsplit_once('/').map_or("", |x| x.0);
    let c = Cliente::abrir(altas, MARCA_CUENTAS, SESIONES_UID, raiz0.as_bytes(), b"", cajon.as_bytes(), VA_CUENTAS).ok_or(Fallo::Cajon)?;
    let r_ = (|| {
        c.orden(a::PROTEGER, 1, 0, 0o755, b"");
        let (e, asa, tam, _) = c.orden(a::BUSCAR, 1, 0, 0, nombre);
        let (asa, antes) = match e {
            a::BIEN if c.es_suyo(asa) => (asa, tam as usize),
            a::BIEN | a::NO_EXISTE => {
                if e == a::BIEN {
                    // Uno que no es de `sesiones` en su cajón: fuera (el cajón sí es suyo).
                    c.orden(a::CERRAR, asa, 0, 0, b"");
                    c.orden(a::BORRAR, 1, 0, 0, nombre);
                }
                let (e, asa, ..) = c.orden(a::CREAR, 1, a::FICHERO as u64, 0, nombre);
                if e != a::BIEN {
                    return Err(Fallo::Disco(e));
                }
                (asa, 0)
            }
            e => return Err(Fallo::Disco(e)),
        };
        c.orden(a::PROTEGER, asa, 0, 0o644, b"");
        let v = c.ventana().ok_or(Fallo::Disco(a::ERROR_DEL_DISCO))?;
        let largo = texto.len().max(antes);
        if largo > v.len() {
            c.orden(a::CERRAR, asa, 0, 0, b"");
            return Err(Fallo::Disco(a::SIN_SITIO));
        }
        v[..texto.len()].copy_from_slice(texto);
        match antes.saturating_sub(texto.len()) {
            0 => {}
            1 => v[texto.len()] = b'\n',
            sobra => {
                v[texto.len()] = b'#';
                v[texto.len() + 1..largo - 1].fill(b' ');
                v[largo - 1] = b'\n';
                let _ = sobra;
            }
        }
        let (e, _, escrito, _) = c.orden(a::ESCRIBIR, asa, 0, largo as u64, b"");
        let recortado = if e == a::BIEN && largo > texto.len() { c.orden(a::TAMANO, asa, texto.len() as u64, 0, b"").0 } else { a::BIEN };
        c.orden(a::CERRAR, asa, 0, 0, b"");
        c.orden(a::VACIAR, 0, 0, 0, b"");
        if e != a::BIEN || escrito != largo as u64 {
            return Err(Fallo::Disco(if e != a::BIEN { e } else { a::LLENO }));
        }
        if recortado != a::BIEN {
            return Err(Fallo::Disco(recortado));
        }
        Ok(())
    })();
    c.cerrar(altas);
    r_
}

/// Hace el volumen cifrado `nombre` de la persona `uid` (su `Home:`), con la contraseña `clave` y un código de
/// recuperación (que deja en `codigo`), su raíz suya y 0700 (S6b), y lo deja cerrado. Con `barato`, el Argon2 de las
/// pruebas. Un estado del servicio si no se pudo.
pub fn hacer_volumen(altas: u32, uid: u32, nombre: &[u8], clave: &[u8], barato: bool, codigo: &mut [u8; dashos::cuentas::LARGO_CODIGO]) -> Result<(), i32> {
    let c = Cliente::abrir_como(altas, MARCA_VOLUMEN, uid, a::D_ADMINISTRAR, b"State", VA_VOLUMEN).ok_or(a::ERROR_DEL_DISCO)?;
    let r_ = (|| {
        let v = c.ventana().ok_or(a::ERROR_DEL_DISCO)?;
        let clave = &clave[..clave.len().min(128)];
        v[..clave.len()].copy_from_slice(clave);
        let tipo = if barato { 2 } else { 1 };
        // El servicio borra la contraseña de la ventana al copiarla, y deja ahí el código (donde estaba ella): no se
        // borra aquí hasta copiarlo. Se espera a que acabe: el volumen queda hecho aunque aquí se deje de esperar.
        let (e, _, _, largo) = c.orden_entera(a::HACER_VOLUMEN, 0, tipo | a::CON_RECUPERACION, clave.len() as u64, nombre);
        if e != a::BIEN {
            v[..clave.len()].fill(0);
            return Err(e);
        }
        if largo as usize != codigo.len() {
            v[..codigo.len()].fill(0);
            c.orden(a::CERRAR_VOLUMEN, 0, 0, 0, nombre);
            return Err(a::MAL_FORMADO);
        }
        codigo.copy_from_slice(&v[..dashos::cuentas::LARGO_CODIGO]);
        v[..codigo.len()].fill(0);
        // Su raíz, solo suya (nace 0755).
        let (e, raiz, ..) = c.orden(a::VOLUMEN, 0, 0, 0, nombre);
        let protegido = if e == a::BIEN { c.orden(a::PROTEGER, raiz, 0, 0o700, b"").0 } else { e };
        if e == a::BIEN {
            c.orden(a::CERRAR, raiz, 0, 0, b"");
        }
        let cerrado = c.orden(a::CERRAR_VOLUMEN, 0, 0, 0, nombre).0;
        c.orden(a::VACIAR, 0, 0, 0, b"");
        if protegido != a::BIEN {
            return Err(protegido);
        }
        if cerrado != a::BIEN {
            return Err(cerrado);
        }
        Ok(())
    })();
    c.cerrar(altas);
    r_
}

/// Rama `cuentas-2`: la contraseña nueva del volumen `nombre` (el `Home:` de una cuenta), sin reescribir sus datos
/// (`CAMBIAR_CLAVE`), con un cliente con el derecho de administrar. Con `codigo` (Some), lo de ahora es el código de
/// recuperación, que se gasta: el nuevo queda en `codigo`. El estado del servicio (`PROTEGIDO` si lo de ahora no vale).
/// Las contraseñas solo pasan por la ventana, y se borran.
pub fn cambiar_clave(altas: u32, nombre: &[u8], vieja: &[u8], nueva: &[u8], codigo: Option<&mut [u8; dashos::cuentas::LARGO_CODIGO]>) -> i32 {
    let Some(c) = Cliente::abrir_como(altas, MARCA_VOLUMEN, SESIONES_UID, a::D_ADMINISTRAR, b"State", VA_VOLUMEN) else { return a::ERROR_DEL_DISCO };
    let (vieja, nueva) = (&vieja[..vieja.len().min(128)], &nueva[..nueva.len().min(128)]);
    let Some(v) = c.ventana() else {
        c.cerrar(altas);
        return a::ERROR_DEL_DISCO;
    };
    v[..vieja.len()].copy_from_slice(vieja);
    v[vieja.len()..vieja.len() + nueva.len()].copy_from_slice(nueva);
    let largos = vieja.len() as u64 | (nueva.len() as u64) << 32;
    let con_codigo = codigo.is_some();
    let (mut e, _, _, largo) = c.orden_entera(a::CAMBIAR_CLAVE, 0, if con_codigo { a::CON_CODIGO } else { 0 }, largos, nombre);
    // El código nuevo, que el servicio dejó al principio de la ventana, antes de borrarla (antes se borraba primero y el
    // código salía a ceros: lo vio la comprobación del disco).
    if let Some(codigo) = codigo {
        if e == a::BIEN && largo as usize == codigo.len() {
            codigo.copy_from_slice(&v[..dashos::cuentas::LARGO_CODIGO]);
        } else if e == a::BIEN {
            e = a::MAL_FORMADO;
        }
    }
    // Por si el servicio no llegó a leerlas; y el código, fuera.
    v[..(vieja.len() + nueva.len()).max(dashos::cuentas::LARGO_CODIGO)].fill(0);
    c.orden(a::VACIAR, 0, 0, 0, b"");
    c.cerrar(altas);
    e
}

/// Quita del todo el volumen `nombre` (el de una cuenta borrada a la que se le acabó el plazo), con un cliente con el
/// derecho de administrar. El estado del servicio.
pub fn quitar_volumen(altas: u32, nombre: &[u8]) -> i32 {
    let Some(c) = Cliente::abrir_como(altas, MARCA_VOLUMEN, SESIONES_UID, a::D_ADMINISTRAR, b"State", VA_VOLUMEN) else { return a::ERROR_DEL_DISCO };
    let e = c.orden_entera(a::QUITAR_VOLUMEN, 0, 0, 0, nombre).0;
    c.orden(a::VACIAR, 0, 0, 0, b"");
    c.cerrar(altas);
    e
}
