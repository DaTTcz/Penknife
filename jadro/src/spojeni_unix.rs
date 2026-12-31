//! Spojení přes `/dev/usb/lp*` (Linux).

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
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
    let Ok(m) = port.metadata() else { return Some(Potiz::BezPortu) };
    let c = std::ffi::CString::new(port.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c` je platný řetězec ukončený nulou.
    if unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) } == 0 {
        return None;
    }
    let skupiny = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let ja = std::env::var("USER").unwrap_or_default();
    // Do skupiny správce nikoho neposílat.
    let pusti = m.mode() & 0o060 == 0o060 && m.gid() != 0;
    Some(potiz_skupiny(pusti.then_some(m.gid()), &skupiny, &ja))
}

fn potiz_skupiny(gid: Option<u32>, skupiny: &str, ja: &str) -> Potiz {
    let radek = skupiny.lines().map(|r| r.split(':').collect::<Vec<_>>()).find(|r| {
        gid.is_some() && r.get(2).and_then(|g| g.parse().ok()) == gid
    });
    match radek {
        Some(r) if r.get(3).is_some_and(|c| c.split(',').any(|j| !ja.is_empty() && j == ja)) => Potiz::Prihlaseni,
        r => Potiz::Prava { skupina: r.map(|r| r[0].to_string()) },
    }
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

    #[test]
    fn rada_k_pravum() {
        let s = "root:x:0:\nlp:x:7:jana,petr\nlpadmin:x:120:eva\n";
        let lp = Potiz::Prava { skupina: Some("lp".into()) };
        assert_eq!(potiz_skupiny(Some(7), s, "eva"), lp);
        assert_eq!(lp.prikaz().unwrap(), "sudo usermod -aG lp $USER");
        assert_eq!(potiz_skupiny(Some(7), s, "petr"), Potiz::Prihlaseni);
        assert_eq!(potiz_skupiny(None, s, "petr"), Potiz::Prava { skupina: None });
    }
}
