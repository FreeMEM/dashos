// R3 (docs/RUST_STD_LOOP.md): ficheros y red con el std de Rust, desde el Shell. Va al disco como
// `SYS:Programs/posix-rust`, y el guion del Shell lo ejecuta dos veces: `posix-rust ficheros uno "dos tres"` desde
// `Home:` y `posix-rust red`. Lo mismo que `posix/pruebas/ficheros.c` y `red.c`, con std::fs y std::net.
// R4: sin argumentos, como lo arranca el lanzador de la barra (sin Shell): argumentos, entorno, el cajón actual, un
// fichero en HOME y un hilo.
// SPDX-License-Identifier: MPL-2.0

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::Duration;

struct Cuenta {
    que: &'static str,
    mal: u32,
}

impl Cuenta {
    fn mira(&mut self, que: &str, bien: bool) {
        println!("posix-rust {}: {} {}", self.que, que, if bien { "bien" } else { "MAL" });
        if !bien {
            self.mal += 1;
        }
    }
    fn fin(self) -> i32 {
        if self.mal == 0 {
            println!("posix-rust {}: todo bien", self.que);
            0
        } else {
            println!("posix-rust {}: {} MAL", self.que, self.mal);
            10
        }
    }
}

fn ficheros(args: &[String]) -> i32 {
    let mut c = Cuenta { que: "ficheros", mal: 0 };
    let lista: String = args.iter().map(|a| format!(" [{a}]")).collect();
    println!("posix-rust ficheros: {} argumentos:{}", args.len(), lista);
    let cwd = std::env::current_dir().unwrap_or_default();
    println!("posix-rust ficheros: el cajón actual es {}", cwd.display());

    let _ = fs::remove_dir_all("PruebaRust");
    c.mira("create_dir", fs::create_dir("PruebaRust").is_ok());
    c.mira("create_dir otra vez da AlreadyExists", fs::create_dir("PruebaRust").map_err(|e| e.kind()) == Err(ErrorKind::AlreadyExists));
    c.mira("set_current_dir", std::env::set_current_dir("PruebaRust").is_ok());

    let escrito = File::create("nota.txt").and_then(|mut f| f.write_all("línea uno\nlínea dos\n".as_bytes()));
    let lineas: Vec<String> = File::open("nota.txt").map(|f| BufReader::new(f).lines().map_while(Result::ok).collect()).unwrap_or_default();
    c.mira("escribir y leer por líneas", escrito.is_ok() && lineas == ["línea uno", "línea dos"]);
    let anadido = OpenOptions::new().append(true).open("nota.txt").and_then(|mut f| f.write_all(b"tres\n"));
    let todo = fs::read_to_string("nota.txt").unwrap_or_default();
    c.mira("añadir", anadido.is_ok() && todo.ends_with("línea dos\ntres\n"));
    let m = fs::metadata("nota.txt");
    c.mira("metadata", m.as_ref().map(|m| m.is_file() && m.len() == todo.len() as u64).unwrap_or(false));
    let mut trozo = [0u8; 4];
    let leido = File::open("nota.txt").and_then(|mut f| {
        f.seek(SeekFrom::End(-5))?;
        f.read_exact(&mut trozo)
    });
    c.mira("seek y read_exact", leido.is_ok() && &trozo == b"tres");
    c.mira("un camino absoluto", fs::metadata(cwd.join("PruebaRust/nota.txt")).is_ok());
    c.mira("NotFound", fs::metadata("no-esta").map_err(|e| e.kind()).err() == Some(ErrorKind::NotFound));
    c.mira("rename", fs::rename("nota.txt", "otra.txt").is_ok() && fs::metadata("otra.txt").is_ok());
    let nombres: Vec<String> = fs::read_dir(".").map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    c.mira("read_dir", nombres == ["otra.txt"]);
    let raiz: Vec<String> = fs::read_dir("/").map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    c.mira("read_dir de la raíz (los volúmenes)", raiz.iter().any(|n| n == "Home") && raiz.iter().any(|n| n == "SYS"));
    let canon = fs::canonicalize("otra.txt");
    if let Err(e) = &canon {
        println!("posix-rust ficheros: canonicalize: {e}");
    }
    c.mira("canonicalize", canon.map(|p| p == cwd.join("PruebaRust/otra.txt")).unwrap_or(false));
    c.mira("remove_file", fs::remove_file("otra.txt").is_ok());
    let _ = std::env::set_current_dir("..");
    fs::create_dir_all("PruebaRust/a/b").ok();
    fs::write("PruebaRust/a/b/c.txt", b"x").ok();
    c.mira("create_dir_all y remove_dir_all", fs::remove_dir_all("PruebaRust").is_ok() && fs::metadata("PruebaRust").is_err());
    eprintln!("posix-rust ficheros: por la salida de errores");
    c.fin()
}

fn red() -> i32 {
    let mut c = Cuenta { que: "red", mal: 0 };
    let ip = ("localhost", 7).to_socket_addrs().ok().and_then(|mut a| a.find(|a| a.is_ipv4()));
    c.mira("to_socket_addrs de localhost da 127.0.0.1", ip.map(|a| a.ip()) == Some(Ipv4Addr::LOCALHOST.into()));

    let eco: SocketAddr = (Ipv4Addr::new(10, 0, 2, 100), 7).into();
    match TcpStream::connect_timeout(&eco, Duration::from_secs(10)) {
        Ok(mut s) => {
            let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
            let hola = b"hola por TCP desde Rust\n";
            let mut b = [0u8; 24];
            c.mira("TCP: connect, write y read con el eco", s.write_all(hola).and_then(|_| s.read_exact(&mut b)).is_ok() && &b == hola);
            c.mira("local_addr y peer_addr", s.local_addr().map(|a| a.port() != 0).unwrap_or(false) && s.peer_addr().map(|a| a.port() == 7).unwrap_or(false));
            let _ = s.set_nodelay(true);
            let mut bien = true;
            let mut ida = vec![0u8; 16384];
            let mut vuelta = vec![0u8; 16384];
            for vez in 0..12 {
                for (i, x) in ida.iter_mut().enumerate() {
                    *x = (i * 7 + vez) as u8;
                }
                bien = bien && s.write_all(&ida).and_then(|_| s.read_exact(&mut vuelta)).is_ok() && ida == vuelta;
            }
            c.mira("TCP: 192 KB de ida y vuelta", bien);
        }
        Err(e) => {
            println!("posix-rust red: connect: {e}");
            c.mira("TCP: connect, write y read con el eco", false);
        }
    }

    let u = UdpSocket::bind("0.0.0.0:0");
    let mut b = [0u8; 64];
    let r = u.and_then(|u| {
        u.set_read_timeout(Some(Duration::from_secs(5)))?;
        u.send_to(b"hola por UDP desde Rust", "10.0.2.53:4007")?;
        u.recv_from(&mut b)
    });
    c.mira("UDP: send_to y recv_from con el eco", matches!(r, Ok((n, de)) if &b[..n] == b"hola por UDP desde Rust" && de.port() == 4007));

    // Escuchar: red_entra.py entra por el 7779, manda una línea y espera el eco.
    let paso = |que: &str, e: std::io::Error| {
        println!("posix-rust red: {que}: {e}");
        e
    };
    // QEMU acepta en el PC antes de que aquí se escuche, y reintenta la entrada después: la primera que llega puede ser
    // un intento viejo que red_entra.py ya dejó (se lee su línea, o nada, y contestar da EPIPE). Se acepta hasta que
    // una contesta.
    let bien = TcpListener::bind("0.0.0.0:7779").map_err(|e| paso("bind", e)).and_then(|o| {
        for _ in 0..10 {
            let (mut s, _) = o.accept().map_err(|e| paso("accept", e))?;
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let mut linea = String::new();
            BufReader::new(s.try_clone().map_err(|e| paso("try_clone", e))?).read_line(&mut linea).ok();
            if linea.is_empty() {
                continue;
            }
            if s.write_all(linea.as_bytes()).is_err() {
                continue;
            }
            return Ok(linea == "hola desde fuera\n");
        }
        Ok(false)
    });
    c.mira("bind, listen y accept: entra uno de fuera y se le hace eco", matches!(bien, Ok(true)));
    c.fin()
}

fn lanzador() -> i32 {
    let mut c = Cuenta { que: "lanzador", mal: 0 };
    let args: Vec<String> = std::env::args().collect();
    c.mira(&format!("{} argumento ({})", args.len(), args.first().map(String::as_str).unwrap_or("?")), args.len() == 1);
    let home = std::env::var("HOME").unwrap_or_default();
    c.mira(&format!("HOME={}", home), !home.is_empty());
    let actual = std::env::current_dir();
    c.mira(&format!("cajón actual {:?}", actual.as_deref().unwrap_or(std::path::Path::new("?"))), actual.is_ok());
    let camino = std::path::Path::new(&home).join("posix-rust-lanzador.txt");
    let escrito = fs::write(&camino, "desde el lanzador\n").is_ok();
    let leido = fs::read_to_string(&camino).map(|t| t == "desde el lanzador\n").unwrap_or(false);
    let borrado = fs::remove_file(&camino).is_ok();
    c.mira("un fichero en HOME: escrito, leído y borrado", escrito && leido && borrado);
    let hilo = std::thread::spawn(|| 6 * 7).join().ok();
    c.mira("un hilo", hilo == Some(42));
    c.fin()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let codigo = match args.first().map(String::as_str) {
        Some("ficheros") => ficheros(&args[1..]),
        Some("red") => red(),
        None => lanzador(),
        _ => {
            eprintln!("uso: posix-rust ficheros|red [argumentos]");
            2
        }
    };
    std::process::exit(codigo);
}
