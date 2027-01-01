//! DashOS: insistir a un equipo que no contesta no deja sin red a los demás (docs/bitacoras/red-vecinos.md).
//!
//! Una red de mentira con el reloj a mano: los equipos encendidos contestan al ARP; los apagados, nada. Sin nuestro cambio en
//! `src/iface/neighbor.rs` fallan siempre cuatro: las tres de los apagados y la de las preguntas por segundo.

use std::collections::VecDeque;

use smoltcp::iface::{Config, Interface, SocketSet, SocketStorage};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{
    ArpOperation, ArpPacket, ArpRepr, EthernetAddress, EthernetFrame, EthernetProtocol, IpCidr,
    IpProtocol, Ipv4Address, Ipv4Packet, Ipv4Repr, TcpPacket, UdpPacket, UdpRepr,
};

const YO: Ipv4Address = Ipv4Address::new(10, 0, 0, 1);
const MI_MAC: EthernetAddress = EthernetAddress([2, 0, 0, 0, 0, 1]);
/// Los encendidos son 10.0.0.2 a 10.0.0.9.
const NUEVO: Ipv4Address = Ipv4Address::new(10, 0, 0, 2);

/// El router es el .2; esto, un equipo de fuera.
const ROUTER: Ipv4Address = NUEVO;
const FUERA: Ipv4Address = Ipv4Address::new(198, 51, 100, 7);

fn encendido(ip: Ipv4Address) -> bool {
    ip.octets()[..3] == [10, 0, 0] && (2..10).contains(&ip.octets()[3])
}

/// La red de mentira, con lo que se ha visto pasar: por quién se preguntó y a quién se llamó (el SYN), y cuándo.
#[derive(Default)]
struct Red {
    entrada: VecDeque<Vec<u8>>,
    ahora: i64,
    preguntas: Vec<(i64, Ipv4Address)>,
    llamadas: Vec<(i64, Ipv4Address)>,
    datagramas: Vec<(i64, Ipv4Address)>,
}

impl Red {
    fn sale(&mut self, trama: &[u8]) {
        let eth = EthernetFrame::new_checked(trama).unwrap();
        match eth.ethertype() {
            EthernetProtocol::Arp => {
                let arp = ArpPacket::new_checked(eth.payload()).unwrap();
                let ArpRepr::EthernetIpv4 { operation: ArpOperation::Request, target_protocol_addr: ip, .. } =
                    ArpRepr::parse(&arp).unwrap()
                else {
                    return;
                };
                self.preguntas.push((self.ahora, ip));
                if encendido(ip) {
                    let suya = EthernetAddress([2, 0, 0, 0, 1, ip.octets()[3]]);
                    let r = ArpRepr::EthernetIpv4 {
                        operation: ArpOperation::Reply,
                        source_hardware_addr: suya,
                        source_protocol_addr: ip,
                        target_hardware_addr: MI_MAC,
                        target_protocol_addr: YO,
                    };
                    let mut b = vec![0; 14 + r.buffer_len()];
                    let mut e = EthernetFrame::new_unchecked(&mut b[..]);
                    e.set_src_addr(suya);
                    e.set_dst_addr(MI_MAC);
                    e.set_ethertype(EthernetProtocol::Arp);
                    r.emit(&mut ArpPacket::new_unchecked(e.payload_mut()));
                    self.entrada.push_back(b);
                }
            }
            EthernetProtocol::Ipv4 => {
                let ip = Ipv4Packet::new_checked(eth.payload()).unwrap();
                if ip.next_header() == IpProtocol::Tcp && TcpPacket::new_checked(ip.payload()).unwrap().syn() {
                    self.llamadas.push((self.ahora, ip.dst_addr()));
                }
                if ip.next_header() == IpProtocol::Udp {
                    self.datagramas.push((self.ahora, ip.dst_addr()));
                }
            }
            _ => {}
        }
    }

    /// Cuándo se llamó por primera vez a `ip`.
    fn llamada(&self, ip: Ipv4Address) -> Option<i64> {
        self.llamadas.iter().find(|l| l.1 == ip).map(|l| l.0)
    }
}

struct Rx(Vec<u8>);
struct Tx<'a>(&'a mut Red);

impl RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, n: usize, f: F) -> R {
        let mut b = vec![0; n];
        let r = f(&mut b);
        self.0.sale(&b);
        r
    }
}

impl Device for Red {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        self.entrada.pop_front().map(|b| (Rx(b), Tx(self)))
    }

    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(self))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1514;
        c
    }
}

struct Banco {
    red: Red,
    iface: Interface,
    sockets: SocketSet<'static>,
}

impl Banco {
    fn nuevo() -> Self {
        let mut red = Red::default();
        let mut iface = Interface::new(Config::new(MI_MAC.into()), &mut red, Instant::ZERO);
        iface.update_ip_addrs(|d| d.push(IpCidr::new(YO.into(), 16)).unwrap());
        Banco { red, iface, sockets: SocketSet::new(Vec::<SocketStorage>::new()) }
    }

    fn conectar(&mut self, ip: Ipv4Address) {
        let bufer = || tcp::SocketBuffer::new(vec![0; 1024]);
        let mut s = tcp::Socket::new(bufer(), bufer());
        let puerto = 40_000 + self.sockets.iter().count() as u16;
        s.connect(self.iface.context(), (ip, 80), puerto).unwrap();
        self.sockets.add(s);
    }

    /// Deja correr el reloj hasta `ms`, de 10 en 10.
    fn hasta(&mut self, ms: i64) {
        while self.red.ahora < ms {
            self.iface.poll(Instant::from_millis(self.red.ahora), &mut self.red, &mut self.sockets);
            self.red.ahora += 10;
        }
    }
}

/// Uno insiste a un equipo apagado; otro conecta con uno encendido, por el que nadie había preguntado.
#[test]
fn uno_apagado_no_para_a_los_demas() {
    let mut b = Banco::nuevo();
    b.conectar(Ipv4Address::new(10, 0, 0, 66));
    b.hasta(300);
    b.conectar(NUEVO);
    b.hasta(10_000);
    let t = b.red.llamada(NUEVO).expect("nunca llama al equipo nuevo");
    assert!(t < 400, "tarda {} ms en llamar al equipo nuevo", t - 300);
}

/// Lo mismo con quien insiste a muchos: todas las conexiones que admite el servicio de DashOS menos una.
#[test]
fn muchos_apagados_no_paran_a_los_demas() {
    let mut b = Banco::nuevo();
    for i in 0..31 {
        b.conectar(Ipv4Address::new(10, 0, 0, 100 + i));
    }
    b.hasta(300);
    b.conectar(NUEVO);
    b.hasta(10_000);
    let t = b.red.llamada(NUEVO).expect("nunca llama al equipo nuevo");
    assert!(t < 400, "tarda {} ms en llamar al equipo nuevo", t - 300);
}

/// Con el router ya conocido, su dirección caduca a los 60 s. Si entonces alguien insiste a un equipo apagado, hay que volver a
/// preguntar por el router, y se tiene que poder: si no, se queda sin Internet todo el mundo.
#[test]
fn uno_apagado_no_deja_sin_router() {
    let mut b = Banco::nuevo();
    b.iface.routes_mut().add_default_ipv4_route(ROUTER).unwrap();
    b.conectar(FUERA);
    b.hasta(100);
    assert!(b.red.llamada(FUERA).is_some(), "la prueba no prueba nada: no sale por el router");
    b.sockets = SocketSet::new(Vec::<SocketStorage>::new());
    b.hasta(55_000);
    b.conectar(Ipv4Address::new(10, 0, 0, 66));
    b.hasta(61_300);
    let otro = Ipv4Address::new(198, 51, 100, 8);
    b.conectar(otro);
    b.hasta(75_000);
    let t = b.red.llamada(otro).expect("nunca llama al de fuera");
    assert!(t < 61_400, "tarda {} ms en llamar al de fuera", t - 61_300);
}

/// La dirección del router caduca a los 60 s aunque no pare de haber tráfico por él: lo que llega trae la dirección del de fuera, no
/// la suya. Lo que se para el tráfico entonces es lo que tarda en contestar (aquí, una vuelta de 10 ms).
#[test]
fn al_caducar_el_router_el_trafico_casi_no_para() {
    let mut b = Banco::nuevo();
    b.iface.routes_mut().add_default_ipv4_route(ROUTER).unwrap();
    let bufer = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0; 256]);
    let mut s = udp::Socket::new(bufer(), bufer());
    s.bind(5000).unwrap();
    let s = b.sockets.add(s);
    while b.red.ahora < 130_000 {
        let _ = b.sockets.get_mut::<udp::Socket>(s).send_slice(b"hola", (FUERA, 9));
        b.red.entrada.push_back(de_fuera());
        b.hasta(b.red.ahora + 10);
    }
    let preguntas: Vec<i64> = b.red.preguntas.iter().map(|p| p.0).collect();
    let t: Vec<i64> = b.red.datagramas.iter().map(|d| d.0).collect();
    let paron = t.windows(2).map(|w| w[1] - w[0]).max().unwrap();
    println!("preguntas por el router a los {preguntas:?} ms; el parón más largo, {paron} ms; {} datagramas", t.len());
    assert!(preguntas.len() >= 3, "la prueba no prueba nada: no caduca");
    assert!(paron <= 30, "se para {paron} ms");
}

/// Una trama con un datagrama para nosotros.
fn datagrama(de: Ipv4Address, mac: EthernetAddress, puerto_de: u16, puerto: u16) -> Vec<u8> {
    let udp = UdpRepr { src_port: puerto_de, dst_port: puerto };
    let ip = Ipv4Repr {
        src_addr: de,
        dst_addr: YO,
        next_header: IpProtocol::Udp,
        payload_len: udp.header_len() + 4,
        hop_limit: 64,
    };
    let mut t = vec![0; 14 + ip.buffer_len() + ip.payload_len];
    let mut e = EthernetFrame::new_unchecked(&mut t[..]);
    e.set_src_addr(mac);
    e.set_dst_addr(MI_MAC);
    e.set_ethertype(EthernetProtocol::Ipv4);
    let mut p = Ipv4Packet::new_unchecked(e.payload_mut());
    ip.emit(&mut p, &Default::default());
    udp.emit(
        &mut UdpPacket::new_unchecked(p.payload_mut()),
        &de.into(),
        &YO.into(),
        4,
        |d| d.copy_from_slice(b"hola"),
        &Default::default(),
    );
    t
}

/// Un datagrama que llega de fuera por el router.
fn de_fuera() -> Vec<u8> {
    datagrama(FUERA, EthernetAddress([2, 0, 0, 0, 1, 2]), 9, 5000)
}

/// Por cada uno se sigue preguntando, y no más de una vez por segundo.
#[test]
fn por_cada_uno_una_pregunta_por_segundo() {
    let mut b = Banco::nuevo();
    let apagados: Vec<_> = (0..4).map(|i| Ipv4Address::new(10, 0, 0, 100 + i)).collect();
    for &ip in &apagados {
        b.conectar(ip);
        b.conectar(ip); // dos conexiones al mismo no preguntan el doble
    }
    b.hasta(5_000);
    for ip in apagados {
        let t: Vec<i64> = b.red.preguntas.iter().filter(|p| p.1 == ip).map(|p| p.0).collect();
        assert!(t.len() >= 4, "{ip}: solo se pregunta {} veces en 5 s", t.len());
        assert!(t.windows(2).all(|w| w[1] - w[0] >= 1_000), "{ip}: se pregunta demasiado seguido: {t:?}");
    }
}

/// Quien manda paquetes desde direcciones inventadas (y hay que contestar que ese puerto está cerrado) no consigue que
/// llenemos la red de preguntas.
#[test]
fn direcciones_inventadas_no_llenan_la_red() {
    let mut b = Banco::nuevo();
    for i in 0..1_000u32 {
        let de = Ipv4Address::new(10, 0, 4 + (i >> 8) as u8, i as u8);
        let t = datagrama(de, EthernetAddress([2, 0, 0, 0, 9, 9]), 9, 9);
        b.red.entrada.push_back(t);
    }
    b.hasta(1_000);
    let n = b.red.preguntas.len();
    assert!(n > 0, "la prueba no prueba nada: no hay que preguntar por nadie");
    assert!(n <= 64, "{n} preguntas en un segundo");
}
