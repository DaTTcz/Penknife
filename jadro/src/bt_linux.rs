//! Hledání plotru přes BlueZ (D-Bus) a spojení přes soket RFCOMM.

use std::collections::HashMap;
use std::io;
use std::net::TcpStream;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

use zbus::blocking::{Connection, Proxy, fdo::ObjectManagerProxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::bluetooth::{Adresa, KANAL, Zarizeni};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const ZARIZENI: &str = "org.bluez.Device1";
const HLEDANI: Duration = Duration::from_secs(10);

struct Bluez {
    spojeni: Connection,
    adapter: OwnedObjectPath,
}

type Vlastnosti = HashMap<String, OwnedValue>;

fn hodnota<T: TryFrom<OwnedValue>>(v: &Vlastnosti, co: &str) -> Option<T> {
    T::try_from(v.get(co)?.try_clone().ok()?).ok()
}

impl Bluez {
    fn otevri() -> Result<Bluez, String> {
        let spojeni = Connection::system().map_err(|e| t!("Bluetooth v systému neběží ({0}).", e))?;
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
    let b = Bluez::otevri()?;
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

pub fn pripoj(adresa: Adresa) -> Result<TcpStream, String> {
    let b = Bluez::otevri()?;
    if let Some((cesta, _)) = b.zarizeni()?.into_iter().find(|(_, z)| z.adresa == adresa && !z.sparovane) {
        // Na PIN nebo potvrzení se zeptá systém.
        b.volej(&cesta, ZARIZENI, "Pair")
            .map_err(|e| t!("Plotr se nespároval. Spáruj ho v nastavení Bluetooth a zkus to znovu. ({0})", e))?;
    }
    spoj(adresa).map_err(|e| match e.raw_os_error() {
        Some(libc::EHOSTDOWN | libc::EHOSTUNREACH | libc::ETIMEDOUT | libc::EAGAIN | libc::EINPROGRESS) => {
            t!("Plotr přes Bluetooth neodpovídá. Je zapnutý a není k němu připojený telefon?").into()
        }
        Some(libc::ECONNREFUSED | libc::EBUSY) => t!("Plotr spojení odmítl. Není k němu připojený jiný program nebo telefon?").into(),
        Some(libc::EACCES | libc::EPERM) => t!("Plotr není spárovaný. Spáruj ho v nastavení Bluetooth.").into(),
        _ => t!("Spojení přes Bluetooth selhalo: {0}", e),
    })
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

fn spoj(adresa: Adresa) -> io::Result<TcpStream> {
    let ok = |n: libc::c_int| if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n) };
    // SAFETY: nový deskriptor hned přebírá OwnedFd.
    let s = unsafe {
        let n = ok(libc::socket(libc::AF_BLUETOOTH, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, BTPROTO_RFCOMM))?;
        OwnedFd::from_raw_fd(n)
    };
    let mut a = AdresaRfcomm { rodina: libc::AF_BLUETOOTH as _, adresa: adresa.0, kanal: KANAL };
    a.adresa.reverse();
    let cekani = libc::timeval { tv_sec: 20, tv_usec: 0 };
    // SAFETY: obě struktury žijí po celou dobu volání a předává se jejich skutečná velikost.
    unsafe {
        let n = size_of_val(&cekani) as libc::socklen_t;
        ok(libc::setsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_SNDTIMEO, (&raw const cekani).cast(), n))?;
        ok(libc::connect(s.as_raw_fd(), (&raw const a).cast(), size_of_val(&a) as libc::socklen_t))?;
    }
    Ok(TcpStream::from(s))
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
