//! El servidor FUSE de virtio-fs con carpetas en memoria: peticiones byte a byte como las describe
//! `docs/spec/virtio-fs.md`, y las de un invitado hostil.

use std::cell::RefCell;
use std::rc::Rc;

use caja_vmm::virtio::fuse::{errno::*, op, EnMemoria, Servidor, BANDERAS_INIT, MAX_LEER, MAX_NODOS, MAX_WRITE};

const UID: u32 = 1100;

struct Banco {
    s: Servidor,
    fs: Rc<RefCell<EnMemoria>>,
    unique: u64,
}

/// Una respuesta: error (negativo o 0) y cuerpo.
#[derive(Debug)]
struct R {
    error: i32,
    cuerpo: Vec<u8>,
}

impl R {
    fn bien(&self) -> &[u8] {
        assert_eq!(self.error, 0, "error {}", self.error);
        &self.cuerpo
    }
    fn u64(&self, i: usize) -> u64 {
        u64::from_le_bytes(self.bien()[i..i + 8].try_into().unwrap())
    }
    fn u32(&self, i: usize) -> u32 {
        u32::from_le_bytes(self.bien()[i..i + 4].try_into().unwrap())
    }
}

fn args(partes: &[&[u8]]) -> Vec<u8> {
    partes.concat()
}

fn nombre(n: &str) -> Vec<u8> {
    let mut v = n.as_bytes().to_vec();
    v.push(0);
    v
}

fn le32(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn le64(v: u64) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

impl Banco {
    fn nuevo() -> Self {
        let fs = Rc::new(RefCell::new(EnMemoria::default()));
        let s = Servidor::nuevo(Box::new(fs.clone()), UID, UID);
        Banco { s, fs, unique: 0 }
    }

    fn crudo(&mut self, pet: &[u8], cabe: usize) -> Option<Vec<u8>> {
        self.s.atender(pet, cabe)
    }

    fn pedir_en(&mut self, opcode: u32, nodeid: u64, a: &[u8], cabe: usize) -> R {
        self.unique += 2;
        let mut p = Vec::new();
        p.extend_from_slice(&((40 + a.len()) as u32).to_le_bytes());
        p.extend_from_slice(&opcode.to_le_bytes());
        p.extend_from_slice(&self.unique.to_le_bytes());
        p.extend_from_slice(&nodeid.to_le_bytes());
        p.extend_from_slice(&[0; 16]);
        p.extend_from_slice(a);
        let r = self.s.atender(&p, cabe).expect("sin respuesta");
        let len = u32::from_le_bytes(r[0..4].try_into().unwrap()) as usize;
        assert_eq!(len, r.len(), "len de la cabecera de salida");
        assert!(len >= 16 && len <= cabe);
        assert_eq!(u64::from_le_bytes(r[8..16].try_into().unwrap()), self.unique);
        let error = i32::from_le_bytes(r[4..8].try_into().unwrap());
        assert!((-511..=0).contains(&error));
        if error != 0 {
            assert_eq!(len, 16, "con error, solo la cabecera");
        }
        R { error, cuerpo: r[16..].to_vec() }
    }

    fn pedir(&mut self, opcode: u32, nodeid: u64, a: &[u8]) -> R {
        self.pedir_en(opcode, nodeid, a, 16 + MAX_LEER)
    }

    fn sin_respuesta(&mut self, opcode: u32, nodeid: u64, a: &[u8]) {
        let mut p = Vec::new();
        p.extend_from_slice(&((40 + a.len()) as u32).to_le_bytes());
        p.extend_from_slice(&opcode.to_le_bytes());
        p.extend_from_slice(&[0; 32]);
        p[16..24].copy_from_slice(&nodeid.to_le_bytes());
        p.extend_from_slice(a);
        assert!(self.s.atender(&p, 4096).is_none());
    }

    fn init(&mut self) -> R {
        // Lo que ofrece un Linux 6.18: todo lo de la lista y más.
        let a = args(&[&le32(7), &le32(45), &le32(1 << 20), &le32(0xffff_ffff), &le32(0x7ff), &[0; 44]]);
        self.pedir(op::INIT, 0, &a)
    }

    fn montado() -> Self {
        let mut b = Self::nuevo();
        b.init().bien();
        b
    }

    fn lookup(&mut self, dir: u64, n: &str) -> R {
        self.pedir(op::LOOKUP, dir, &nombre(n))
    }

    fn crear(&mut self, dir: u64, n: &str, flags: u32) -> (u64, u64) {
        let r = self.pedir(op::CREATE, dir, &args(&[&le32(flags), &le32(0o100644), &le32(0o022), &le32(0), &nombre(n)]));
        assert_eq!(r.bien().len(), 144);
        (r.u64(0), r.u64(128))
    }

    fn escribir(&mut self, id: u64, fh: u64, desde: u64, datos: &[u8]) -> R {
        let a = args(&[&le64(fh), &le64(desde), &le32(datos.len() as u32), &[0; 20], datos]);
        self.pedir(op::WRITE, id, &a)
    }

    fn leer(&mut self, id: u64, fh: u64, desde: u64, cuanto: u32) -> R {
        self.pedir(op::READ, id, &args(&[&le64(fh), &le64(desde), &le32(cuanto), &[0; 20]]))
    }

    fn release(&mut self, op_: u32, id: u64, fh: u64) -> R {
        self.pedir(op_, id, &args(&[&le64(fh), &[0; 16]]))
    }

    fn abrir(&mut self, id: u64, flags: u32) -> u64 {
        self.pedir(op::OPEN, id, &args(&[&le32(flags), &le32(0)])).u64(0)
    }

    /// Lista un cajón entero con READDIR de `tam` en `tam` bytes: (nombre, ino, tipo).
    fn listar(&mut self, id: u64, tam: u32) -> Vec<(String, u64, u32)> {
        let fh = self.pedir(op::OPENDIR, id, &args(&[&le32(0), &le32(0)])).u64(0);
        let mut v = Vec::new();
        let mut desde = 0u64;
        loop {
            let r = self.pedir(op::READDIR, id, &args(&[&le64(fh), &le64(desde), &le32(tam), &[0; 20]]));
            let d = r.bien();
            if d.is_empty() {
                break;
            }
            assert!(d.len() <= tam as usize);
            let mut i = 0;
            while i < d.len() {
                let ino = u64::from_le_bytes(d[i..i + 8].try_into().unwrap());
                let off = u64::from_le_bytes(d[i + 8..i + 16].try_into().unwrap());
                let nl = u32::from_le_bytes(d[i + 16..i + 20].try_into().unwrap()) as usize;
                let tipo = u32::from_le_bytes(d[i + 20..i + 24].try_into().unwrap());
                assert_ne!(off, 0);
                v.push((String::from_utf8(d[i + 24..i + 24 + nl].to_vec()).unwrap(), ino, tipo));
                desde = off;
                i += (24 + nl).next_multiple_of(8);
            }
            assert_eq!(i, d.len(), "entradas alineadas a 8");
        }
        self.release(op::RELEASEDIR, id, fh).bien();
        v
    }
}

/// El modo de un fuse_attr dentro de un fuse_entry_out (40 + 60) o de un fuse_attr_out (16 + 60).
const MODO_ENTRY: usize = 100;
const MODO_ATTR: usize = 76;

#[test]
fn init_negocia() {
    let mut b = Banco::nuevo();
    // Antes de INIT, nada.
    assert_eq!(b.pedir(op::GETATTR, 1, &[0; 16]).error, -EIO);
    let r = b.init();
    let d = r.bien();
    assert_eq!(d.len(), 64);
    assert_eq!(r.u32(0), 7);
    assert_eq!(r.u32(4), 36);
    assert_eq!(r.u32(8), 131_072);
    assert_eq!(r.u32(12), BANDERAS_INIT);
    assert_eq!(r.u32(20), MAX_WRITE as u32);
    assert_eq!(u16::from_le_bytes([d[28], d[29]]), 32);
    // Solo se devuelven bits ofrecidos.
    let mut b = Banco::nuevo();
    let r = b.pedir(op::INIT, 0, &args(&[&le32(7), &le32(31), &le32(4096), &le32(0x21)]));
    assert_eq!(r.u32(12), 0x21);
    assert_eq!(r.u32(4), 31);
    // Versiones que no: EPROTO.
    let mut b = Banco::nuevo();
    assert_eq!(b.pedir(op::INIT, 0, &args(&[&le32(8), &le32(45), &le32(0), &le32(0)])).error, -EPROTO);
    assert_eq!(b.pedir(op::INIT, 0, &args(&[&le32(7), &le32(22), &le32(0), &le32(0)])).error, -EPROTO);
    assert_eq!(b.pedir(op::INIT, 0, &le32(7)).error, -EINVAL);
    // Con poco sitio, la respuesta se recorta.
    let mut b = Banco::nuevo();
    let r = b.pedir_en(op::INIT, 0, &args(&[&le32(7), &le32(45), &le32(0), &le32(0)]), 16 + 24);
    assert_eq!(r.bien().len(), 24);
}

#[test]
fn raiz_buscar_y_atributos() {
    let mut b = Banco::montado();
    b.fs.borrow_mut().poner("Documentos/Carta.txt", b"hola");
    let r = b.pedir(op::GETATTR, 1, &[0; 16]);
    assert_eq!(r.bien().len(), 104);
    assert_eq!(r.u32(MODO_ATTR) & 0o170000, 0o040000);
    assert_eq!(r.u64(16), 1, "ino de la raíz");
    let r = b.lookup(1, "Documentos");
    assert_eq!(r.bien().len(), 128);
    let doc = r.u64(0);
    assert!(doc > 1);
    assert_eq!(r.u64(8), 0, "generación");
    assert_eq!(r.u64(16), 1, "entry_valid");
    assert_eq!(r.u32(MODO_ENTRY) & 0o170000, 0o040000);
    // Sin distinguir mayúsculas: el mismo nodo.
    assert_eq!(b.lookup(1, "DOCUMENTOS").u64(0), doc);
    let r = b.lookup(doc, "carta.TXT");
    assert_eq!(r.u64(40 + 8), 4, "tamaño");
    assert_eq!(r.u32(MODO_ENTRY), 0o100644);
    assert_eq!(r.u32(40 + 68), UID);
    assert_eq!(r.u32(40 + 72), UID);
    let carta = r.u64(0);
    assert_eq!(r.u64(40), carta, "ino = nodeid");
    // Lo que no está: ENOENT, sin recordar nada.
    assert_eq!(b.lookup(doc, "nada").error, -ENOENT);
    // Buscar dentro de un fichero: ENOTDIR.
    assert_eq!(b.lookup(carta, "x").error, -ENOTDIR);
    // "." y "..", nunca: ENOENT.
    assert_eq!(b.lookup(doc, "..").error, -ENOENT);
    assert_eq!(b.lookup(doc, ".").error, -ENOENT);
    assert_eq!(b.lookup(1, "Documentos/Carta.txt").error, -ENOENT);
}

#[test]
fn crear_escribir_leer() {
    let mut b = Banco::montado();
    let (id, fh) = b.crear(1, "nuevo.txt", 0o1 | 0o100);
    let datos: Vec<u8> = (0..5000u32).map(|i| i as u8).collect();
    let r = b.escribir(id, fh, 0, &datos);
    assert_eq!(r.u32(0), 5000);
    // Más allá del final: hueco con ceros.
    assert_eq!(b.escribir(id, fh, 6000, b"fin").u32(0), 3);
    b.release(op::RELEASE, id, fh).bien();
    assert_eq!(b.fs.borrow().datos("nuevo.txt").unwrap().len(), 6003);
    // Leer: hasta llenar, aunque DashOS dé de 1000 en 1000.
    let fh = b.abrir(id, 0);
    let r = b.leer(id, fh, 0, 4096);
    assert_eq!(r.bien(), &datos[..4096]);
    let r = b.leer(id, fh, 5998, 4096);
    assert_eq!(r.bien(), &[0, 0, b'f', b'i', b'n']);
    assert!(b.leer(id, fh, 7000, 10).bien().is_empty());
    // Escribir por un fh de solo lectura: EBADF.
    assert_eq!(b.escribir(id, fh, 0, b"x").error, -EBADF);
    // Con poco sitio en la cadena, se recorta.
    let r = b.pedir_en(op::READ, id, &args(&[&le64(fh), &le64(0), &le32(4096), &[0; 20]]), 16 + 100);
    assert_eq!(r.bien(), &datos[..100]);
    b.pedir(op::FLUSH, id, &args(&[&le64(fh), &[0; 16]])).bien();
    b.pedir(op::FSYNC, id, &args(&[&le64(fh), &[0; 8]])).bien();
    assert_eq!(b.fs.borrow().vaciados, 1);
    b.release(op::RELEASE, id, fh).bien();
    // Crear con O_EXCL lo que existe: EEXIST; sin él, se abre (y con O_TRUNC se vacía).
    let r = b.pedir(op::CREATE, 1, &args(&[&le32(0o301), &le32(0o100644), &le32(0), &le32(0), &nombre("NUEVO.txt")]));
    assert_eq!(r.error, -EEXIST);
    let (id2, fh2) = b.crear(1, "Nuevo.TXT", 0o1001);
    assert_eq!(id2, id);
    b.release(op::RELEASE, id, fh2).bien();
    assert!(b.fs.borrow().datos("nuevo.txt").unwrap().is_empty());
    assert_eq!(b.s.vivos().1, 0);
}

#[test]
fn listar_con_offsets() {
    let mut b = Banco::montado();
    for i in 0..300 {
        b.fs.borrow_mut().poner(&format!("muchos/fichero-con-nombre-largo-{i:03}"), b"x");
    }
    b.fs.borrow_mut().poner("muchos/Sub/dentro", b"");
    let dir = b.lookup(1, "muchos").u64(0);
    let sub = b.lookup(dir, "sub").u64(0);
    // En trozos pequeños, para pasar por los offsets.
    let v = b.listar(dir, 4096);
    assert_eq!(v.len(), 2 + 301);
    assert_eq!((v[0].0.as_str(), v[0].1, v[0].2), (".", dir, 4));
    assert_eq!((v[1].0.as_str(), v[1].1, v[1].2), ("..", 1, 4));
    let s = v.iter().find(|e| e.0 == "Sub").unwrap();
    assert_eq!((s.1, s.2), (sub, 4), "el ino de uno conocido es su nodeid");
    let f = v.iter().find(|e| e.0 == "fichero-con-nombre-largo-007").unwrap();
    assert_eq!(f.2, 8);
    assert_ne!(f.1, 0);
    // Con un offset más allá del final: vacío.
    let fh = b.pedir(op::OPENDIR, dir, &[0; 8]).u64(0);
    assert!(b.pedir(op::READDIR, dir, &args(&[&le64(fh), &le64(u64::MAX), &le32(4096), &[0; 20]])).bien().is_empty());
    // El fh de un cajón no vale para leer, ni el de otro nodo.
    assert_eq!(b.leer(dir, fh, 0, 10).error, -EBADF);
    assert_eq!(b.pedir(op::READDIR, sub, &args(&[&le64(fh), &le64(0), &le32(4096), &[0; 20]])).error, -EBADF);
    // OPENDIR de un fichero y OPEN de un cajón.
    let f = b.lookup(dir, "fichero-con-nombre-largo-001").u64(0);
    assert_eq!(b.pedir(op::OPENDIR, f, &[0; 8]).error, -ENOTDIR);
    assert_eq!(b.pedir(op::OPEN, dir, &[0; 8]).error, -EISDIR);
}

#[test]
fn borrar_y_cajones() {
    let mut b = Banco::montado();
    let r = b.pedir(op::MKDIR, 1, &args(&[&le32(0o755), &le32(0o022), &nombre("Cosas")]));
    let cosas = r.u64(0);
    assert_eq!(r.u32(MODO_ENTRY), 0o040755);
    assert_eq!(b.pedir(op::MKDIR, 1, &args(&[&le32(0o755), &le32(0), &nombre("cosas")])).error, -EEXIST);
    let (f, fh) = b.crear(cosas, "a", 1);
    b.release(op::RELEASE, f, fh).bien();
    // RMDIR de un cajón con algo: ENOTEMPTY; UNLINK de un cajón: EISDIR; RMDIR de un fichero: ENOTDIR.
    assert_eq!(b.pedir(op::RMDIR, 1, &nombre("Cosas")).error, -ENOTEMPTY);
    assert_eq!(b.pedir(op::UNLINK, 1, &nombre("Cosas")).error, -EISDIR);
    assert_eq!(b.pedir(op::RMDIR, cosas, &nombre("a")).error, -ENOTDIR);
    // Borrar algo abierto: sigue leyéndose por su fh hasta cerrarlo; su nodo ya no tiene camino.
    let fh = b.abrir(f, 2);
    b.escribir(f, fh, 0, b"dato").bien();
    b.pedir(op::UNLINK, cosas, &nombre("A")).bien();
    assert_eq!(b.pedir(op::GETATTR, f, &[0; 16]).error, -ESTALE);
    assert_eq!(b.lookup(cosas, "a").error, -ENOENT);
    b.release(op::RELEASE, f, fh).bien();
    b.pedir(op::RMDIR, 1, &nombre("cosas")).bien();
    assert_eq!(b.pedir(op::UNLINK, 1, &nombre("nada")).error, -ENOENT);
    // MKNOD de un fichero normal vale; de otra cosa, EPERM. SYMLINK y LINK, EPERM.
    let r = b.pedir(op::MKNOD, 1, &args(&[&le32(0o100600), &le32(0), &le32(0), &le32(0), &nombre("vacio")]));
    assert_eq!(r.u32(MODO_ENTRY), 0o100600);
    assert_eq!(b.pedir(op::MKNOD, 1, &args(&[&le32(0o010600), &le32(0), &le32(0), &le32(0), &nombre("fifo")])).error, -EPERM);
    assert_eq!(b.pedir(op::SYMLINK, 1, &args(&[&nombre("x"), &nombre("y")])).error, -EPERM);
    assert_eq!(b.pedir(op::LINK, 1, &args(&[&le64(2), &nombre("y")])).error, -EPERM);
}

#[test]
fn renombrar() {
    let mut b = Banco::montado();
    b.fs.borrow_mut().poner("a/fichero", b"1");
    b.fs.borrow_mut().poner("a/otro", b"22");
    b.fs.borrow_mut().poner("b/x", b"");
    let a = b.lookup(1, "a").u64(0);
    let bb = b.lookup(1, "b").u64(0);
    let f = b.lookup(a, "fichero").u64(0);
    let ren = |b: &mut Banco, d: u64, v: &str, d2: u64, n: &str| b.pedir(op::RENAME, d, &args(&[&le64(d2), &nombre(v), &nombre(n)]));
    // Pisar un fichero: queda el movido, con su mismo nodo.
    ren(&mut b, a, "fichero", a, "otro").bien();
    assert_eq!(b.fs.borrow().datos("a/otro"), Some(&b"1"[..]));
    assert_eq!(b.lookup(a, "otro").u64(0), f);
    // Mover a otro cajón.
    ren(&mut b, a, "otro", bb, "movido").bien();
    assert_eq!(b.lookup(bb, "movido").u64(0), f);
    let r = b.pedir(op::GETATTR, f, &[0; 16]);
    assert_eq!(r.u64(16 + 8), 1);
    // Solo las mayúsculas.
    ren(&mut b, bb, "movido", bb, "MOVIDO").bien();
    assert_eq!(b.fs.borrow().nombre("b/movido"), Some("MOVIDO"));
    ren(&mut b, bb, "MOVIDO", bb, "MOVIDO").bien();
    // NOREPLACE con destino: EEXIST; otras banderas: EINVAL.
    let r2 = |b: &mut Banco, fl: u32| b.pedir(op::RENAME2, bb, &args(&[&le64(bb), &le32(fl), &le32(0), &nombre("movido"), &nombre("x")]));
    assert_eq!(r2(&mut b, 1).error, -EEXIST);
    assert_eq!(r2(&mut b, 2).error, -EINVAL);
    // Un cajón dentro de sí mismo: EINVAL. Fichero sobre cajón: EISDIR; cajón sobre fichero: ENOTDIR.
    assert_eq!(ren(&mut b, 1, "a", a, "dentro").error, -EINVAL);
    assert_eq!(ren(&mut b, bb, "movido", 1, "a").error, -EISDIR);
    assert_eq!(ren(&mut b, 1, "a", bb, "x").error, -ENOTDIR);
    // Un cajón sobre otro con algo: ENOTEMPTY; sobre uno vacío, lo pisa.
    assert_eq!(ren(&mut b, 1, "a", 1, "b").error, -ENOTEMPTY);
    b.pedir(op::MKDIR, 1, &args(&[&le32(0o755), &le32(0), &nombre("vacio")])).bien();
    ren(&mut b, 1, "a", 1, "vacio").bien();
    assert_eq!(b.lookup(1, "vacio").u64(0), a);
    assert_eq!(b.lookup(1, "a").error, -ENOENT);
    // Nombres malos.
    assert_eq!(ren(&mut b, 1, "b", 1, "..").error, -EINVAL);
    assert_eq!(ren(&mut b, 1, "b", 1, "a/b").error, -EINVAL);
    assert_eq!(ren(&mut b, 1, "b", 1, "a:b").error, -EINVAL);
}

#[test]
fn setattr_y_statfs() {
    let mut b = Banco::montado();
    b.fs.borrow_mut().poner("f", b"0123456789");
    let f = b.lookup(1, "f").u64(0);
    let setattr = |b: &mut Banco, id: u64, valid: u32, tam: u64, mtime: u64, modo: u32, uid: u32| {
        let mut a = vec![0u8; 88];
        a[0..4].copy_from_slice(&valid.to_le_bytes());
        a[16..24].copy_from_slice(&tam.to_le_bytes());
        a[40..48].copy_from_slice(&mtime.to_le_bytes());
        a[68..72].copy_from_slice(&modo.to_le_bytes());
        a[76..80].copy_from_slice(&uid.to_le_bytes());
        b.pedir(op::SETATTR, id, &a)
    };
    let r = setattr(&mut b, f, 1 << 3, 4, 0, 0, 0);
    assert_eq!(r.u64(16 + 8), 4);
    assert_eq!(b.fs.borrow().datos("f"), Some(&b"0123"[..]));
    let r = setattr(&mut b, f, 1 | 1 << 5, 0, 1_700_000_000, 0o4755, 0);
    assert_eq!(r.u32(MODO_ATTR), 0o100755, "sin setuid");
    assert_eq!(r.u64(16 + 32), 1_700_000_000);
    b.fs.borrow_mut().ahora = 42;
    assert_eq!(setattr(&mut b, f, 1 << 5 | 1 << 8, 0, 7, 0, 0).u64(16 + 32), 42);
    assert_eq!(setattr(&mut b, f, 1 << 1, 0, 0, 0, 0).error, -EPERM);
    setattr(&mut b, f, 1 << 1, 0, 0, 0, UID).bien();
    assert_eq!(setattr(&mut b, 1, 1 << 3, 0, 0, 0, 0).error, -EISDIR);
    assert_eq!(setattr(&mut b, f, 1 << 3, u64::MAX, 0, 0, 0).error, -EFBIG);
    assert_eq!(b.pedir(op::SETATTR, f, &[0; 40]).error, -EINVAL);
    let r = b.pedir(op::STATFS, 1, &[]);
    assert_eq!(r.bien().len(), 80);
    assert_eq!(r.u64(0), (1 << 30) / 4096);
    assert_eq!(r.u32(44), 255);
}

#[test]
fn olvidar() {
    let mut b = Banco::montado();
    b.fs.borrow_mut().poner("a/b/c", b"");
    let a = b.lookup(1, "a").u64(0);
    let bb = b.lookup(a, "b").u64(0);
    let c = b.lookup(bb, "c").u64(0);
    b.lookup(bb, "C");
    assert_eq!(b.s.vivos().0, 4);
    // Olvidar el padre antes que el hijo: sigue mientras el hijo viva.
    b.sin_respuesta(op::FORGET, a, &le64(1));
    b.sin_respuesta(op::FORGET, bb, &le64(1));
    assert_eq!(b.s.vivos().0, 4);
    b.pedir(op::GETATTR, c, &[0; 16]).bien();
    // Con BATCH_FORGET, de más: todo se va menos la raíz.
    b.sin_respuesta(op::BATCH_FORGET, 0, &args(&[&le32(2), &le32(0), &le64(c), &le64(99), &le64(1), &le64(5)]));
    assert_eq!(b.s.vivos().0, 1);
    assert_eq!(b.pedir(op::GETATTR, c, &[0; 16]).error, -ESTALE);
    b.pedir(op::GETATTR, 1, &[0; 16]).bien();
    // Un nodo nuevo nunca reutiliza el número.
    assert!(b.lookup(1, "a").u64(0) > c);
    // DESTROY lo olvida todo y espera otra INIT.
    b.pedir(op::DESTROY, 0, &[]).bien();
    assert_eq!(b.pedir(op::GETATTR, 1, &[0; 16]).error, -EIO);
    b.init().bien();
}

#[test]
fn hostil() {
    let mut b = Banco::montado();
    b.fs.borrow_mut().poner("f", b"abc");
    // Peticiones cortas o con len que miente.
    let r = b.crudo(&[1, 2, 3], 64).unwrap();
    assert_eq!(i32::from_le_bytes(r[4..8].try_into().unwrap()), -EINVAL);
    let mut p = vec![0u8; 40];
    p[0..4].copy_from_slice(&1000u32.to_le_bytes());
    p[4..8].copy_from_slice(&op::GETATTR.to_le_bytes());
    assert_eq!(i32::from_le_bytes(b.crudo(&p, 64).unwrap()[4..8].try_into().unwrap()), -EINVAL);
    p[0..4].copy_from_slice(&39u32.to_le_bytes());
    assert_eq!(i32::from_le_bytes(b.crudo(&p, 64).unwrap()[4..8].try_into().unwrap()), -EINVAL);
    // Sin sitio para la cabecera de salida: nada.
    assert!(b.crudo(&p, 15).is_none());
    // Extensiones: EINVAL.
    let mut p = vec![0u8; 40 + 16];
    p[0..4].copy_from_slice(&56u32.to_le_bytes());
    p[4..8].copy_from_slice(&op::GETATTR.to_le_bytes());
    p[16..24].copy_from_slice(&1u64.to_le_bytes());
    p[36] = 1;
    assert_eq!(i32::from_le_bytes(b.crudo(&p, 64).unwrap()[4..8].try_into().unwrap()), -EINVAL);
    // nodeid inventados y el 0.
    assert_eq!(b.pedir(op::GETATTR, 12345, &[0; 16]).error, -ESTALE);
    assert_eq!(b.pedir(op::GETATTR, 0, &[0; 16]).error, -EINVAL);
    assert_eq!(b.lookup(777, "f").error, -ESTALE);
    // Nombres sin 0, no UTF-8, largos.
    assert_eq!(b.pedir(op::LOOKUP, 1, b"f").error, -EINVAL);
    assert_eq!(b.pedir(op::LOOKUP, 1, &[0xff, 0xfe, 0]).error, -EINVAL);
    assert_eq!(b.lookup(1, &"x".repeat(300)).error, -ENAMETOOLONG);
    assert_eq!(b.pedir(op::MKDIR, 1, &args(&[&le32(0o755), &le32(0), &nombre("")])).error, -EINVAL);
    assert_eq!(b.pedir(op::MKDIR, 1, &args(&[&le32(0o755), &le32(0), &nombre("..")])).error, -EINVAL);
    // fh inventados.
    let f = b.lookup(1, "f").u64(0);
    assert_eq!(b.leer(f, 999, 0, 10).error, -EBADF);
    assert_eq!(b.release(op::RELEASE, f, 999).error, -EBADF);
    // WRITE con size que no es lo que trae, o de más.
    let fh = b.abrir(f, 2);
    let a = args(&[&le64(fh), &le64(0), &le32(10), &[0; 20], b"abc"]);
    assert_eq!(b.pedir(op::WRITE, f, &a).error, -EINVAL);
    let a = args(&[&le64(fh), &le64(u64::MAX - 1), &le32(3), &[0; 20], b"abc"]);
    assert_eq!(b.pedir(op::WRITE, f, &a).error, -EFBIG);
    let grande = vec![0u8; MAX_WRITE + 1];
    assert_eq!(b.escribir(f, fh, 0, &grande).error, -EINVAL);
    // READ con desplazamiento que desborda; con size enorme, recortado.
    assert_eq!(b.leer(f, fh, u64::MAX, 10).error, -EINVAL);
    assert_eq!(b.leer(f, fh, 0, u32::MAX).bien(), b"abc");
    // FORGET de la raíz, de inventados y con cuentas enormes: nada.
    b.sin_respuesta(op::FORGET, 1, &le64(u64::MAX));
    b.sin_respuesta(op::FORGET, 4242, &le64(1));
    b.sin_respuesta(op::BATCH_FORGET, 0, &args(&[&le32(u32::MAX), &le32(0)]));
    b.pedir(op::GETATTR, 1, &[0; 16]).bien();
    // Lo que no se hace: ENOSYS, ENOTTY o EINVAL, sin romper nada.
    assert_eq!(b.pedir(op::IOCTL, f, &[0; 32]).error, -ENOTTY);
    assert_eq!(b.pedir(op::READLINK, f, &[]).error, -EINVAL);
    assert_eq!(b.pedir(22, f, &[0; 8]).error, -ENOSYS);
    assert_eq!(b.pedir(9999, f, &[]).error, -ENOSYS);
    assert_eq!(b.pedir(op::READDIRPLUS, 1, &[0; 40]).error, -ENOSYS);
    // Una INIT big-endian: sin respuesta.
    let mut p = vec![0u8; 56];
    p[0..4].copy_from_slice(&56u32.to_le_bytes());
    p[4..8].copy_from_slice(&op::INIT_BSWAP.to_le_bytes());
    assert!(b.crudo(&p, 4096).is_none());
    // Otra INIT con la sesión abierta: empieza de nuevo y suelta lo abierto.
    b.init().bien();
    assert_eq!(b.s.vivos(), (1, 0));
    assert!(b.fs.borrow().abiertos.is_empty());
}

#[test]
fn tope_de_nodos() {
    let mut b = Banco::montado();
    const { assert!(MAX_NODOS > 1000) };
    // No se llega al tope en una prueba, pero buscar sin olvidar no crece por nombres repetidos.
    b.fs.borrow_mut().poner("f", b"");
    for _ in 0..1000 {
        b.lookup(1, "f").bien();
    }
    assert_eq!(b.s.vivos().0, 2);
}
