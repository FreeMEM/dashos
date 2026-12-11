//! Pruebas de la imagen de `SYS:` al montar (`usuario/src/archivos_sistema.rs`, Paq-sistema) sobre DashFS de verdad en
//! memoria: entra la preparada, queda por buena, vuelve atrás si no llegó a estar sana, se tira una preparada que no
//! vale (sin manifiesto, o que quiere tapar `State`), lo tirado se borra poco a poco, y volver cuando se pide.

use super::archivos_sistema as sis;
use dashfs::{DiskMemory, FileSystem, Node, Transaction, TreePtr};
use sis::Hecho;


fn dir(tx: &mut Transaction<DiskMemory>, p: TreePtr<Node>, n: &str) -> TreePtr<Node> {
    match tx.find_node(p, n) { Ok(x) => x.ptr(), Err(_) => tx.create_node(p, n, Node::MODE_DIR | 0o755, 1, 0).unwrap().ptr() }
}
fn fich(tx: &mut Transaction<DiskMemory>, p: TreePtr<Node>, n: &str, d: &[u8]) {
    let x = tx.create_node(p, n, Node::MODE_FILE | 0o644, 1, 0).unwrap();
    tx.write_node(x.ptr(), 0, d, 1, 0).unwrap();
}
fn imagen(tx: &mut Transaction<DiskMemory>, raiz: TreePtr<Node>, v: &str, cubre: &str) {
    let s = dir(tx, raiz, "System");
    fich(tx, s, "Manifest", format!("DASHOS-SYSTEM 1\nVersion: {v}\nSerial: {v}\nCovers: {cubre}\n\nD\tSystem\t755\n").as_bytes());
    let c = dir(tx, raiz, "C");
    fich(tx, c, "version", v.as_bytes());
}
fn leer(fs: &mut FileSystem<DiskMemory>, ruta: &[&str]) -> Option<String> {
    fs.tx(|tx| {
        let mut p = TreePtr::root();
        for (i, n) in ruta.iter().enumerate() {
            let x = tx.find_node(p, n)?;
            if i + 1 == ruta.len() {
                if x.data().is_dir() { return Ok(String::from("<cajón>")); }
                let mut b = vec![0u8; x.data().size() as usize];
                tx.read_node_inner(&x, 0, &mut b)?;
                return Ok(String::from_utf8(b).unwrap());
            }
            p = x.ptr();
        }
        unreachable!()
    }).ok()
}
#[test]
fn aplicar_sano_volver_y_tirar() {
    let mut fs = FileSystem::create(DiskMemory::new(64 << 20), None, 0, 0).unwrap();
    let h = (5, 0);
    // Sin State/System: nada.
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Nada);
    fs.tx(|tx| {
        let r = TreePtr::root();
        imagen(tx, r, "1", "C System");
        let st = dir(tx, r, "State");
        let s = dir(tx, st, "System");
        let pk = dir(tx, r, "Packages");
        fich(tx, pk, "x", b"de paq");
        let n = dir(tx, s, "Next");
        imagen(tx, n, "2", "C System");
        Ok(())
    }).unwrap();
    // Entra la 2.
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Aplicada("2".into(), "1".into()));
    assert_eq!(leer(&mut fs, &["C", "version"]).as_deref(), Some("2"));
    assert_eq!(leer(&mut fs, &["State", "System", "Previous", "C", "version"]).as_deref(), Some("1"));
    assert_eq!(leer(&mut fs, &["Packages", "x"]).as_deref(), Some("de paq"));
    assert!(leer(&mut fs, &["State", "System", "Trial"]).is_some());
    // Sana.
    assert_eq!(sis::sano(&mut fs, h).unwrap(), Some("2".into()));
    assert_eq!(sis::sano(&mut fs, h).unwrap(), None);
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Nada);
    assert_eq!(leer(&mut fs, &["State", "System", "Result"]).as_deref(), Some("applied 2 1\n"));
    // La 3, con un cajón más, no llega a estar sana.
    fs.tx(|tx| {
        let st = tx.find_node(TreePtr::root(), "State")?.ptr();
        let s = tx.find_node(st, "System")?.ptr();
        let n = dir(tx, s, "Next");
        imagen(tx, n, "3", "C System Libs");
        let l = dir(tx, n, "Libs");
        fich(tx, l, "nueva.library", b"3");
        Ok(())
    }).unwrap();
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Aplicada("3".into(), "2".into()));
    assert_eq!(leer(&mut fs, &["Libs", "nueva.library"]).as_deref(), Some("3"));
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Vuelta("3".into(), "2".into()));
    assert_eq!(leer(&mut fs, &["C", "version"]).as_deref(), Some("2"));
    assert_eq!(leer(&mut fs, &["Libs"]), None);
    assert_eq!(leer(&mut fs, &["State", "System", "Previous"]), None);
    assert_eq!(leer(&mut fs, &["State", "System", "Result"]).as_deref(), Some("rolled-back 3 2\n"));
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Nada);
    // Un Next sin manifiesto se tira.
    fs.tx(|tx| {
        let st = tx.find_node(TreePtr::root(), "State")?.ptr();
        let s = tx.find_node(st, "System")?.ptr();
        let n = dir(tx, s, "Next");
        dir(tx, n, "C");
        Ok(())
    }).unwrap();
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Nada);
    assert_eq!(leer(&mut fs, &["State", "System", "Next"]), None);
    // Un Next que quiere tapar State no vale: se tira, sin tocar nada.
    fs.tx(|tx| {
        let st = tx.find_node(TreePtr::root(), "State")?.ptr();
        let s = tx.find_node(st, "System")?.ptr();
        let n = dir(tx, s, "Next");
        imagen(tx, n, "9", "C System State");
        Ok(())
    }).unwrap();
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Nada);
    assert_eq!(leer(&mut fs, &["C", "version"]).as_deref(), Some("2"));
    // Lo de tirar se borra entero, poco a poco.
    let (n, queda) = sis::tirar(&mut fs, 3);
    assert!(n == 3 && queda);
    let (n2, queda) = sis::tirar(&mut fs, 1000);
    assert!(n2 > 0);
    assert!(!queda);
    assert_eq!(leer(&mut fs, &["State", "System", "Discard"]), None);
    // Volver, pedido: con una Previous.
    fs.tx(|tx| {
        let st = tx.find_node(TreePtr::root(), "State")?.ptr();
        let s = tx.find_node(st, "System")?.ptr();
        let n = dir(tx, s, "Next");
        imagen(tx, n, "4", "C System");
        Ok(())
    }).unwrap();
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Aplicada("4".into(), "2".into()));
    assert_eq!(sis::sano(&mut fs, h).unwrap(), Some("4".into()));
    fs.tx(|tx| {
        let st = tx.find_node(TreePtr::root(), "State")?.ptr();
        let s = tx.find_node(st, "System")?.ptr();
        fich(tx, s, "Rollback", b"");
        Ok(())
    }).unwrap();
    assert_eq!(sis::al_montar(&mut fs, h).unwrap(), Hecho::Pedida("4".into(), "2".into()));
    assert_eq!(leer(&mut fs, &["C", "version"]).as_deref(), Some("2"));
    assert_eq!(leer(&mut fs, &["State", "System", "Previous", "C", "version"]).as_deref(), Some("4"));
}
