//! Hledání plotru přes BlueZ (D-Bus) a spojení přes soket RFCOMM.

use std::collections::HashMap;
use std::io;
use std::net::TcpStream;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy, connection, fdo::ObjectManagerProxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::bluetooth::{Adresa, KANAL, Nespojeno, Zarizeni};
use crate::zaznam::pis;

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const ZARIZENI: &str = "org.bluez.Device1";
const HLEDANI: Duration = Duration::from_secs(10);
/// Bez limitu by zaseknutá služba Bluetooth zdržela program navždy.
const ODPOVED_BLUEZ: Duration = Duration::from_secs(8);
/// Při párování potvrzuje člověk.
const PAROVANI: Duration = Duration::from_secs(60);
/// Zapnutý plotr se spojí do pár sekund.
const SPOJOVANI: Duration = Duration::from_secs(12);

struct Bluez {
    spojeni: Connection,
    adapter: OwnedObjectPath,
}

type Vlastnosti = HashMap<String, OwnedValue>;

fn hodnota<T: TryFrom<OwnedValue>>(v: &Vlastnosti, co: &str) -> Option<T> {
    T::try_from(v.get(co)?.try_clone().ok()?).ok()
}

impl Bluez {
    fn otevri(limit: Duration) -> Result<Bluez, String> {
        let spojeni = connection::Builder::system().and_then(|b| b.method_timeout(limit).build()).map_err(|e| t!("Bluetooth v systému neběží ({0}).", e))?;
        let mut adaptery = objekty(&spojeni, ADAPTER)?;
        adaptery.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
        let zapnuty = |v: &Vlastnosti| hodnota::<bool>(v, "Powered") == Some(true);
        if adaptery.is_empty() {
            return Err(t!("Počítač nemá Bluetooth.").into());
        }
        let adapter = adaptery.into_iter().find(|a| zapnuty(&a.1)).ok_or(t!("Bluetooth je vypnutý, zapni ho v systému."))?.0;
        Ok(Bluez { spojeni, adapter })
    }

    fn volej(&self, cesta: &OwnedObjectPath, rozhrani: &str, co: &str) -> Result<(), zbus::Error> {
        Proxy::new(&self.spojeni, BLUEZ, cesta, rozhrani)?.call(co, &())
    }

    /// Když systém plotr pořád vede jako připojený, i když mu program žádné
    /// spojení nedrží, zbylo tam mrtvé z minula a nové by na něm uvázlo.
    fn uklid(&self, cesta: &OwnedObjectPath) {
        let pripojeny = || {
            let p = Proxy::new(&self.spojeni, BLUEZ, cesta, "org.freedesktop.DBus.Properties").ok()?;
            let v: OwnedValue = p.call("Get", &(ZARIZENI, "Connected")).ok()?;
            bool::try_from(v).ok()
        };
        if pripojeny() != Some(true) {
            return;
        }
        let v = self.volej(cesta, ZARIZENI, "Disconnect");
        let konec = Instant::now() + Duration::from_secs(3);
        while pripojeny() == Some(true) && Instant::now() < konec {
            std::thread::sleep(Duration::from_millis(100));
        }
        pis(&format!("BT: v systému zbylo staré spojení, zavření: {v:?}"));
    }

    fn zarizeni(&self) -> Result<Vec<(OwnedObjectPath, Zarizeni)>, String> {
        let predpona = format!("{}/", self.adapter.as_str());
        let z = objekty(&self.spojeni, ZARIZENI)?.into_iter().filter(|(c, _)| c.as_str().starts_with(&predpona));
        Ok(z.filter_map(|(c, v)| {
            let z = Zarizeni {
                nazev: hodnota(&v, "Name")?,
                adresa: hodnota::<String>(&v, "Address")?.parse().ok()?,
                sparovane: hodnota(&v, "Paired").unwrap_or(false),
            };
            Some((c, z))
        })
        .collect())
    }
}

fn objekty(spojeni: &Connection, rozhrani: &str) -> Result<Vec<(OwnedObjectPath, Vlastnosti)>, String> {
    let chyba = |e: &dyn std::fmt::Display| t!("Bluetooth v systému neběží ({0}).", e);
    let spravce = ObjectManagerProxy::new(spojeni, BLUEZ, "/").map_err(|e| chyba(&e))?;
    let vse = spravce.get_managed_objects().map_err(|e| chyba(&e))?;
    Ok(vse.into_iter().filter_map(|(c, mut r)| r.remove(rozhrani).map(|v| (c, v))).collect())
}

pub fn zarizeni(hledat: bool) -> Result<Vec<Zarizeni>, String> {
    let b = Bluez::otevri(ODPOVED_BLUEZ)?;
    if hledat {
        // Plotr je klasický Bluetooth, úsporná zařízení nezajímají.
        let filtr = HashMap::from([("Transport", Value::from("bredr"))]);
        let _ = Proxy::new(&b.spojeni, BLUEZ, &b.adapter, ADAPTER)
            .and_then(|a| a.call::<_, _, ()>("SetDiscoveryFilter", &(filtr,)));
        b.volej(&b.adapter, ADAPTER, "StartDiscovery").map_err(|e| t!("Hledání se nespustilo ({0}).", e))?;
        std::thread::sleep(HLEDANI);
    }
    let z = b.zarizeni();
    if hledat {
        // Při hledání se nejde spolehlivě připojit.
        let _ = b.volej(&b.adapter, ADAPTER, "StopDiscovery");
    }
    Ok(z?.into_iter().map(|z| z.1).collect())
}

pub fn pripoj(adresa: Adresa, dal: &mut dyn FnMut() -> bool) -> Result<TcpStream, Nespojeno> {
    let b = Bluez::otevri(ODPOVED_BLUEZ)?;
    let znamy = b.zarizeni()?.into_iter().find(|(_, z)| z.adresa == adresa);
    if let Some((cesta, z)) = &znamy {
        pis(&format!("BT: připojuji, spárovaný {}", z.sparovane));
        sleduj(cesta.clone(), b.adapter.clone());
        b.uklid(cesta);
    }
    if let Some((cesta, _)) = znamy.filter(|(_, z)| !z.sparovane) {
        // Na PIN nebo potvrzení se zeptá systém.
        Bluez::otevri(PAROVANI)?
            .volej(&cesta, ZARIZENI, "Pair")
            .map_err(|e| t!("Plotr se nespároval. Spáruj ho v nastavení Bluetooth a zkus to znovu. ({0})", e))?;
    }
    let od = Instant::now();
    spoj(adresa, dal).map_err(|e| {
        pis(&format!("BT: nespojeno po {} ms: {e}", od.elapsed().as_millis()));
        Nespojeno { znovu: !matches!(e.raw_os_error(), Some(libc::EACCES | libc::EPERM)), popis: popis(e) }
    })
}

fn popis(e: io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::EHOSTDOWN | libc::EHOSTUNREACH | libc::ETIMEDOUT | libc::EAGAIN | libc::EINPROGRESS) => {
            t!("Plotr přes Bluetooth neodpovídá. Zkontroluj, že je zapnutý a není k němu připojený telefon. Když to nepomůže, vypni ho, zapni a zkus to znovu.").into()
        }
        Some(libc::ECONNREFUSED | libc::EBUSY) => t!("Plotr spojení odmítl. Odpoj od něj jiný program nebo telefon. Když to nepomůže, vypni ho, zapni a zkus to znovu.").into(),
        Some(libc::EACCES | libc::EPERM) => t!("Plotr není spárovaný. Spáruj ho v nastavení Bluetooth.").into(),
        _ => t!("Spojení přes Bluetooth selhalo: {0}", e),
    }
}

/// Do záznamu píše, co o spojení hlásí systém. Důvod odpojení jinde není vidět.
/// Hledání, které spustil jiný program, bere rádiu čas a spojení ruší.
fn sleduj(cesta: OwnedObjectPath, adapter: OwnedObjectPath) {
    static BEZI: std::sync::Once = std::sync::Once::new();
    BEZI.call_once(|| {
        std::thread::spawn(move || {
            let vse = || -> zbus::Result<()> {
                let s = Connection::system()?;
                let pravidlo = zbus::MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .sender(BLUEZ)?
                    .path_namespace(adapter.as_ref())?
                    .build();
                for m in zbus::blocking::MessageIterator::for_match_rule(pravidlo, &s, None)? {
                    let m = m?;
                    let hlavicka = m.header();
                    let odkud = hlavicka.path().map(|p| p.as_str().to_string()).unwrap_or_default();
                    if odkud != cesta.as_str() && odkud != adapter.as_str() {
                        continue;
                    }
                    let nazev = hlavicka.member().map(|n| n.to_string()).unwrap_or_default();
                    if nazev == "Disconnected" {
                        let (duvod, popis): (String, String) = m.body().deserialize()?;
                        pis(&format!("systém: odpojeno, {duvod} ({popis})"));
                    } else if let Ok((_, v, _)) = m.body().deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
                    {
                        for (co, popis) in [("Connected", "připojený"), ("Discovering", "hledá zařízení")] {
                            if let Some(p) = hodnota::<bool>(&v, co) {
                                pis(&format!("systém: {popis} {p}"));
                            }
                        }
                    }
                }
                Ok(())
            };
            if let Err(e) = vse() {
                pis(&format!("systém: stav nejde sledovat: {e}"));
            }
        });
    });
}

/// `struct sockaddr_rc` z BlueZ.
#[repr(C)]
struct AdresaRfcomm {
    rodina: libc::sa_family_t,
    /// Od posledního bajtu.
    adresa: [u8; 6],
    kanal: u8,
}

const BTPROTO_RFCOMM: libc::c_int = 3;

fn spoj(adresa: Adresa, dal: &mut dyn FnMut() -> bool) -> io::Result<TcpStream> {
    let ok = |n: libc::c_int| if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n) };
    // SAFETY: nový deskriptor hned přebírá OwnedFd.
    let s = unsafe {
        let n = ok(libc::socket(libc::AF_BLUETOOTH, libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, BTPROTO_RFCOMM))?;
        OwnedFd::from_raw_fd(n)
    };
    let mut a = AdresaRfcomm { rodina: libc::AF_BLUETOOTH as _, adresa: adresa.0, kanal: KANAL };
    a.adresa.reverse();
    // SAFETY: struktura žije po celou dobu volání a předává se její skutečná velikost.
    match ok(unsafe { libc::connect(s.as_raw_fd(), (&raw const a).cast(), size_of_val(&a) as libc::socklen_t) }) {
        Err(e) if e.raw_os_error() != Some(libc::EINPROGRESS) => return Err(e),
        _ => {}
    }
    let s = TcpStream::from(s);
    dockej(&s, SPOJOVANI, dal)?;
    Ok(s)
}

/// Počká, až se spojí soket, který nečeká sám.
fn dockej(s: &TcpStream, limit: Duration, dal: &mut dyn FnMut() -> bool) -> io::Result<()> {
    let konec = Instant::now() + limit;
    loop {
        let mut p = libc::pollfd { fd: s.as_raw_fd(), events: libc::POLLOUT, revents: 0 };
        // SAFETY: jedna platná struktura.
        let n = unsafe { libc::poll(&mut p, 1, 100) };
        if n > 0 {
            return match s.take_error()? {
                Some(e) => Err(e),
                None if p.revents & (libc::POLLERR | libc::POLLHUP) != 0 => Err(io::Error::from_raw_os_error(libc::ECONNREFUSED)),
                None => Ok(()),
            };
        }
        if !dal() || Instant::now() > konec {
            return Err(io::Error::from_raw_os_error(libc::ETIMEDOUT));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresa_ma_tvar_z_bluez() {
        assert_eq!(size_of::<AdresaRfcomm>(), 10);
        assert_eq!(std::mem::offset_of!(AdresaRfcomm, kanal), 8);
    }
}
