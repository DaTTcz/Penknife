//! Spojení přes `/dev/usb/lp*` (Linux).

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::usb::{Nalezeny, Potiz};

/// Plotr podle výrobce a výrobku.
const PLOTR: [&str; 2] = ["045b", "5310"];

pub struct Spojeni(File);

impl Spojeni {
    pub fn otevri(cesta: &str) -> Result<Spojeni, String> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(cesta)
            .map(Spojeni)
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound => t!("{0} neexistuje. Je plotr zapnutý a není ve virtuálce?", cesta),
                ErrorKind::PermissionDenied => {
                    potiz(Path::new(cesta)).map_or(t!("K {0} nemáš práva.", cesta), |p| p.to_string())
                }
                ErrorKind::ResourceBusy => t!("Plotr na USB používá jiný program.").into(),
                _ => format!("{cesta}: {e}"),
            })
    }

    /// Soubor musí být otevřený jako neblokující.
    pub fn ze_souboru(soubor: File) -> Spojeni {
        Spojeni(soubor)
    }

    /// Bez čekání zjistí, jestli je plotr pořád zapojený.
    pub fn zije(&mut self) -> bool {
        let mut p = libc::pollfd { fd: self.0.as_raw_fd(), events: 0, revents: 0 };
        // SAFETY: předává se jeden platný pollfd a deskriptor žije po celou dobu volání.
        unsafe { libc::poll(&mut p, 1, 0) <= 0 }
    }

    fn cekej(&self, udalost: i16, doba: Duration) -> io::Result<bool> {
        let mut p = libc::pollfd { fd: self.0.as_raw_fd(), events: udalost, revents: 0 };
        // SAFETY: předává se jeden platný pollfd a deskriptor žije po celou dobu volání.
        let n = unsafe { libc::poll(&mut p, 1, doba.as_millis().min(i32::MAX as u128) as i32) };
        match n {
            -1 => {
                let e = io::Error::last_os_error();
                if e.kind() == ErrorKind::Interrupted { Ok(false) } else { Err(e) }
            }
            0 => Ok(false),
            _ if p.revents & udalost != 0 => Ok(true),
            _ => Err(io::Error::new(ErrorKind::BrokenPipe, t!("Plotr se odpojil."))),
        }
    }

    /// Kolik bajtů plotr přijal, 0 = do `doba` nic. Pak se volá znovu se stejnými daty.
    pub fn zapis(&mut self, data: &[u8], doba: Duration) -> io::Result<usize> {
        if !self.cekej(libc::POLLOUT, doba)? {
            return Ok(0);
        }
        nic_pri_cekani(self.0.write(data))
    }

    /// Kolik bajtů přišlo, 0 = do `doba` nic.
    pub fn cti(&mut self, kam: &mut [u8], doba: Duration) -> io::Result<usize> {
        if !self.cekej(libc::POLLIN, doba)? {
            return Ok(0);
        }
        nic_pri_cekani(self.0.read(kam))
    }

    /// Počká, až si plotr vezme poslední blok.
    pub fn dokonci(&mut self, doba: Duration) -> io::Result<()> {
        self.cekej(libc::POLLOUT, doba).map(|_| ())
    }
}

fn nic_pri_cekani(v: io::Result<usize>) -> io::Result<usize> {
    match v {
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(0),
        v => v,
    }
}

/// Plotry zapojené do USB, i ty, ke kterým se nejde připojit.
pub fn najdi() -> Vec<Nalezeny> {
    najdi_v(Path::new("/sys/bus/usb/devices"), Path::new("/dev/usb"))
}

fn najdi_v(zarizeni: &Path, porty: &Path) -> Vec<Nalezeny> {
    let slozka = |c: &Path| std::fs::read_dir(c).into_iter().flatten().flatten().map(|d| d.path()).collect::<Vec<_>>();
    let cti = |c: std::path::PathBuf| std::fs::read_to_string(c).unwrap_or_default().trim().to_lowercase();
    let mut nalezene = Vec::new();
    for z in slozka(zarizeni) {
        if [cti(z.join("idVendor")), cti(z.join("idProduct"))] != PLOTR {
            continue;
        }
        let port = slozka(&z).iter().flat_map(|r| slozka(&r.join("usbmisc"))).find_map(|p| Some(porty.join(p.file_name()?)));
        nalezene.push(match port {
            Some(p) => Nalezeny { potiz: potiz(&p), port: p.display().to_string() },
            None => Nalezeny { port: String::new(), potiz: Some(Potiz::BezPortu) },
        });
    }
    nalezene.sort_by(|a, b| a.port.cmp(&b.port));
    nalezene
}

fn potiz(port: &Path) -> Option<Potiz> {
    if !port.exists() {
        return Some(Potiz::BezPortu);
    }
    let c = std::ffi::CString::new(port.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c` je platný řetězec ukončený nulou.
    let smi = unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) } == 0;
    (!smi).then_some(Potiz::Prava)
}

/// Totéž pravidlo, které instalují balíčky deb a rpm.
const PRAVIDLO: &str = include_str!("../../baleni/linux/70-penknife.rules");
/// Běží pod správcem, pravidlo dostane jako první parametr. Platí hned, bez odhlášení.
const POVOLENI: &str = r#"set -e
umask 022
mkdir -p /etc/udev/rules.d
printf '%s' "$1" > /etc/udev/rules.d/70-penknife.rules
udevadm control --reload
udevadm trigger --action=change --subsystem-match=usbmisc
udevadm settle --timeout=3 || true"#;

/// Trvale pustí přihlášeného uživatele k plotru na USB. Na heslo správce se
/// zeptá systém svým oknem, takže volání čeká na uživatele.
pub fn povol() -> Result<(), String> {
    let v = match Command::new("pkexec").args(["/bin/sh", "-c", POVOLENI, "penknife", PRAVIDLO]).output() {
        Ok(v) => v,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(t!("Tady to program sám povolit neumí. Nainstaluj ho z balíčku deb nebo rpm, ten práva nastaví.").into());
        }
        Err(e) => return Err(t!("Přístup se nepovedlo povolit: {0}", e)),
    };
    match v.status.code() {
        Some(0) => {}
        // Zavřené okno s heslem.
        Some(126) => return Err(t!("Bez hesla správce se nic nezměnilo.").into()),
        Some(127) => return Err(t!("Systém povolení odmítl, nic se nezměnilo.").into()),
        _ => return Err(t!("Přístup se nepovedlo povolit: {0}", String::from_utf8_lossy(&v.stderr).trim())),
    }
    for _ in 0..20 {
        if najdi().iter().all(|n| n.potiz != Some(Potiz::Prava)) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(t!("Přístup je povolený. Ještě odpoj a znovu zapoj USB kabel plotru.").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn najde_plotr_mezi_usb_zarizenimi() {
        let d = std::env::temp_dir().join(format!("penknife-usb-{}", std::process::id()));
        let (sys, dev) = (d.join("sys"), d.join("dev"));
        let zarizeni = |jmeno: &str, id: [&str; 2], port: Option<&str>| {
            let z = sys.join(jmeno);
            std::fs::create_dir_all(z.join(format!("{jmeno}:1.0"))).unwrap();
            std::fs::write(z.join("idVendor"), format!("{}\n", id[0])).unwrap();
            std::fs::write(z.join("idProduct"), format!("{}\n", id[1])).unwrap();
            if let Some(p) = port {
                std::fs::create_dir_all(z.join(format!("{jmeno}:1.0/usbmisc/{p}"))).unwrap();
            }
        };
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(dev.join("lp1"), "").unwrap();
        assert_eq!(najdi_v(&sys, &dev), []);
        zarizeni("1-1", ["03f0", "1234"], Some("lp0")); // obyčejná tiskárna
        zarizeni("1-2", PLOTR, Some("lp1"));
        zarizeni("1-3", PLOTR, None);
        let n = najdi_v(&sys, &dev);
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(n.len(), 2);
        assert_eq!(n[0], Nalezeny { port: String::new(), potiz: Some(Potiz::BezPortu) });
        assert_eq!(n[1], Nalezeny { port: dev.join("lp1").display().to_string(), potiz: None });
    }
}
