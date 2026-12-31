//! Nové verze z GitHub Releases: zjištění, stažení a výměna programu.
//!
//! Názvy souborů ve vydání určuje `.github/workflows/build.yml`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use eframe::egui::{self, Color32, ProgressBar, RichText, Ui};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{NAZEV, Okno, PoUlozeni};

pub const VERZE: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/DaTTcz/Penknife/releases/latest";
const STRANKA: &str = "https://github.com/DaTTcz/Penknife/releases/latest";
/// Podklad tlačítka s novou verzí, bílý text je na něm čitelný v obou vzhledech.
const VYZVA: Color32 = Color32::from_rgb(0xb8, 0x4a, 0x00);
const NEJVETSI_SOUBOR: u64 = 300 << 20;

/// Jak se program na počítač dostal, podle toho se aktualizuje.
#[derive(Clone, Debug, PartialEq)]
enum Zpusob {
    /// Samotný program ze zip nebo tar.gz.
    Prenosny,
    AppImage(PathBuf),
    /// Balíček deb nebo rpm patří správci balíčků, program z `cargo` vývojáři.
    /// Tady se jen otevře stránka s vydáním.
    Stranka,
}

/// Na co má ukazovat zástupce v nabídce programů. `None` = z balíčku, má vlastního.
#[cfg(target_os = "linux")]
pub fn pro_zastupce() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    match Zpusob::zjisti(&program) {
        Zpusob::AppImage(c) => Some(c),
        _ if program.starts_with("/usr") || program.starts_with("/opt") => None,
        _ => Some(program),
    }
}

impl Zpusob {
    fn zjisti(program: &Path) -> Zpusob {
        if let Some(c) = std::env::var_os("APPIMAGE").filter(|c| !c.is_empty()) {
            return Zpusob::AppImage(c.into());
        }
        let z_cargo = program.ancestors().nth(2).is_some_and(|c| c.join("CACHEDIR.TAG").exists());
        if z_cargo || (cfg!(unix) && (program.starts_with("/usr") || program.starts_with("/opt"))) {
            return Zpusob::Stranka;
        }
        Zpusob::Prenosny
    }

    fn soubor(&self) -> Option<&'static str> {
        match self {
            Zpusob::AppImage(_) => Some("penknife-x86_64.AppImage"),
            Zpusob::Prenosny if !cfg!(target_arch = "x86_64") => None,
            Zpusob::Prenosny if cfg!(windows) => Some("penknife-x86_64-pc-windows-msvc.zip"),
            Zpusob::Prenosny if cfg!(target_os = "linux") => Some("penknife-x86_64-unknown-linux-gnu.tar.gz"),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct Vydani {
    tag_name: String,
    assets: Vec<Soubor>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Soubor {
    name: String,
    size: u64,
    /// `sha256:…`, počítá ho GitHub při nahrání.
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Nova {
    verze: String,
    /// `None` = nejde vyměnit odsud, otevře se stránka.
    soubor: Option<Soubor>,
}

#[derive(Clone, Debug, PartialEq)]
enum Stav {
    Zjistuji,
    Aktualni,
    Nova(Nova),
    Stahuji(f32),
    Hotovo(String),
    Chyba(String),
}

pub struct Aktualizace {
    ctx: egui::Context,
    /// Zapamatovaný při startu, po výměně už by ho systém nemusel vrátit správně.
    program: PathBuf,
    zpusob: Zpusob,
    stav: Stav,
    pub otevreno: bool,
    posli: Sender<Stav>,
    prijem: Receiver<Stav>,
}

impl Aktualizace {
    /// Rovnou se na pozadí podívá po nové verzi.
    pub fn nove(ctx: egui::Context) -> Self {
        let program = std::env::current_exe().unwrap_or_default();
        let (posli, prijem) = channel();
        let zpusob = Zpusob::zjisti(&program);
        let mut a = Aktualizace { ctx, program, zpusob, stav: Stav::Aktualni, otevreno: false, posli, prijem };
        a.zjisti();
        a
    }

    fn na_pozadi(&self, f: impl FnOnce(&dyn Fn(Stav)) -> Stav + Send + 'static) {
        let (posli, ctx) = (self.posli.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let ohlas = |s| {
                let _ = posli.send(s);
                ctx.request_repaint();
            };
            let konec = f(&ohlas);
            ohlas(konec);
        });
    }

    fn zjisti(&mut self) {
        self.stav = Stav::Zjistuji;
        let z = self.zpusob.clone();
        // Jen vývojové sestavení jde nasměrovat na zkušební server.
        let api = std::env::var("PENKNIFE_API").ok().filter(|_| cfg!(debug_assertions)).unwrap_or(API.into());
        self.na_pozadi(move |_| match nejnovejsi(&api, VERZE, &z) {
            Ok(Some(n)) => Stav::Nova(n),
            Ok(None) => Stav::Aktualni,
            Err(e) => Stav::Chyba(e),
        });
    }

    fn stahni(&mut self, n: Nova, s: Soubor) {
        self.stav = Stav::Stahuji(0.0);
        let z = self.zpusob.clone();
        self.na_pozadi(move |ohlas| {
            let v = stahni(&s, &mut |p| ohlas(Stav::Stahuji(p))).and_then(|d| vymen(&z, &d));
            v.map_or_else(Stav::Chyba, |()| Stav::Hotovo(n.verze))
        });
    }

    /// Co spustit po zavření okna.
    pub fn nova_verze(&self) -> PathBuf {
        match &self.zpusob {
            Zpusob::AppImage(c) => c.clone(),
            _ => self.program.clone(),
        }
    }
}

impl Okno {
    /// Verze na konci řádku s menu a vedle ní výrazné tlačítko, když je co vyměnit.
    /// Volá se zprava doleva. Chyba na pozadí neruší, ukáže se až v dialogu.
    pub fn verze_v_menu(&mut self, ui: &mut Ui) {
        let a = &mut self.aktualizace;
        while let Ok(s) = a.prijem.try_recv() {
            a.stav = s;
        }
        let verze = egui::Button::new(RichText::new(t!("Verze {0}", VERZE)).weak()).frame(false);
        let mut otevrit = ui.add(verze).on_hover_text(t!("Aktualizace")).clicked();
        let vyzva = match &a.stav {
            Stav::Nova(n) => t!("Aktualizovat na {0}", n.verze),
            Stav::Stahuji(p) => t!("Stahuji {0} %", (p * 100.0) as u32),
            Stav::Hotovo(v) => t!("Spustit verzi {0}", v),
            _ => String::new(),
        };
        if !vyzva.is_empty() {
            ui.spacing_mut().button_padding.x = 8.0;
            let b = egui::Button::new(RichText::new(vyzva).strong().color(Color32::WHITE)).fill(VYZVA);
            otevrit |= ui.add(b).clicked();
        }
        if otevrit {
            a.otevreno = true;
            if matches!(a.stav, Stav::Aktualni | Stav::Chyba(_)) {
                a.zjisti();
            }
        }
    }

    pub fn dialog_aktualizace(&mut self, ctx: egui::Context) {
        if !self.aktualizace.otevreno || self.odeslani.is_some() || self.otazka.is_some() {
            return;
        }
        egui::Modal::new(egui::Id::unique("aktualizace")).show(&ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(t!("Aktualizace"));
            ui.add_space(6.0);
            ui.label(t!("Máš {0} {1}.", NAZEV, VERZE));
            let mut spustit = false;
            let mut stahnout = None;
            match &self.aktualizace.stav {
                Stav::Zjistuji => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t!("Hledám novou verzi…"));
                    });
                }
                Stav::Aktualni => {
                    ui.label(t!("Novější verze není."));
                }
                Stav::Nova(n) => {
                    ui.strong(t!("Je tu nová verze {0}.", n.verze));
                    ui.add_space(6.0);
                    if let Some(s) = &n.soubor {
                        if ui.button(t!("Stáhnout a vyměnit ({0} MB)", s.size.div_ceil(1 << 20))).clicked() {
                            stahnout = Some((n.clone(), s.clone()));
                        }
                    } else {
                        ui.label(t!("Stáhni ji ze stránky vydání a nainstaluj stejně jako tuhle."));
                        ui.hyperlink_to(t!("Otevřít stránku vydání"), STRANKA);
                    }
                }
                Stav::Stahuji(p) => {
                    ui.add(ProgressBar::new(*p).show_percentage());
                }
                Stav::Hotovo(v) => {
                    ui.label(t!("Verze {0} je připravená, spustí se příště.", v));
                    ui.add_space(6.0);
                    spustit = ui.button(t!("Zavřít a spustit novou verzi")).clicked();
                }
                Stav::Chyba(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                    ui.hyperlink_to(t!("Otevřít stránku vydání"), STRANKA);
                }
            }
            if let Some((n, s)) = stahnout {
                self.aktualizace.stahni(n, s);
            }
            ui.add_space(8.0);
            if ui.button(t!("Zavřít")).clicked() || spustit {
                self.aktualizace.otevreno = false;
            }
            if spustit {
                self.zeptej_se(PoUlozeni::Restart);
            }
        });
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(concat!("penknife/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build()
        .into()
}

fn cisla(v: &str) -> Option<[u32; 3]> {
    let c: Vec<u32> = v.trim_start_matches('v').split('.').map(|c| c.parse().ok()).collect::<Option<_>>()?;
    c.try_into().ok()
}

fn nejnovejsi(api: &str, mam: &str, z: &Zpusob) -> Result<Option<Nova>, String> {
    let mut r = match agent().get(api).header("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None), // zatím žádné vydání
        Err(e) => return Err(t!("Novou verzi nejde zjistit: {0}", e)),
    };
    let t = r.body_mut().read_to_string().map_err(|e| t!("Novou verzi nejde zjistit: {0}", e))?;
    let v: Vydani = serde_json::from_str(&t).map_err(|e| t!("Odpovědi GitHubu nerozumím: {0}", e))?;
    let nova = cisla(&v.tag_name).ok_or(t!("Vydání má divné číslo verze {0}.", v.tag_name))?;
    if cisla(mam).is_some_and(|m| m >= nova) {
        return Ok(None);
    }
    let soubor = z.soubor().and_then(|j| v.assets.into_iter().find(|s| s.name == j));
    Ok(Some(Nova { verze: v.tag_name.trim_start_matches('v').into(), soubor }))
}

fn stahni(s: &Soubor, postup: &mut dyn FnMut(f32)) -> Result<Vec<u8>, String> {
    let otisk = s.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or(t!("Vydání nemá kontrolní součet."))?;
    let chyba = |e: String| t!("Stažení se nepovedlo: {0}", e);
    let mut r = agent().get(&s.browser_download_url).call().map_err(|e| chyba(e.to_string()))?;
    let mut telo = r.body_mut().with_config().limit(NEJVETSI_SOUBOR).reader();
    let (mut data, mut kus) = (Vec::new(), vec![0; 256 << 10]);
    loop {
        let n = telo.read(&mut kus).map_err(|e| chyba(e.to_string()))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&kus[..n]);
        postup(data.len() as f32 / s.size.max(1) as f32);
    }
    let mam: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if !mam.eq_ignore_ascii_case(otisk) {
        return Err(t!("Stažený soubor je poškozený, nic se nezměnilo. Zkus to znovu.").into());
    }
    Ok(data)
}

fn vymen(z: &Zpusob, data: &[u8]) -> Result<(), String> {
    let chyba = |e: std::io::Error| t!("Program nejde vyměnit: {0}. Máš do jeho složky právo zápisu?", e);
    match z {
        Zpusob::AppImage(c) => nahrad(c, data).map_err(chyba),
        _ => {
            let program = rozbal(data).map_err(|e| t!("Archiv nejde rozbalit: {0}", e))?;
            let docasny = std::env::temp_dir().join(format!("penknife-{}.nova", std::process::id()));
            let v = std::fs::write(&docasny, program).and_then(|()| {
                spustitelny(&docasny)?;
                self_replace::self_replace(&docasny)
            });
            let _ = std::fs::remove_file(&docasny);
            v.map_err(chyba)
        }
    }
}

/// Zapíše vedle a přejmenuje, aby po přerušení nezůstal poloviční soubor.
fn nahrad(kam: &Path, data: &[u8]) -> std::io::Result<()> {
    let vedle = kam.with_extension("nova");
    let v = std::fs::write(&vedle, data).and_then(|()| {
        spustitelny(&vedle)?;
        std::fs::rename(&vedle, kam)
    });
    if v.is_err() {
        let _ = std::fs::remove_file(&vedle);
    }
    v
}

#[cfg(unix)]
fn spustitelny(c: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(c, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn spustitelny(_: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn rozbal(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(data));
    for s in a.entries()? {
        let mut s = s?;
        if s.path()?.file_name().is_some_and(|n| n == "penknife") {
            let mut v = Vec::new();
            s.read_to_end(&mut v)?;
            return Ok(v);
        }
    }
    Err(std::io::Error::other(t!("není v něm program")))
}

#[cfg(windows)]
fn rozbal(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(std::io::Error::other)?;
    let mut v = Vec::new();
    a.by_name("penknife.exe").map_err(std::io::Error::other)?.read_to_end(&mut v)?;
    Ok(v)
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// Na každý dotaz odpoví dalším z připravených těl.
    fn server(odpovedi: Vec<(u16, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresa = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for (kod, telo) in odpovedi {
                let (mut s, _) = l.accept().unwrap();
                let mut b = Vec::new();
                while !b.ends_with(b"\r\n\r\n") {
                    let mut z = [0];
                    s.read_exact(&mut z).unwrap();
                    b.push(z[0]);
                }
                write!(s, "HTTP/1.1 {kod} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", telo.len()).unwrap();
                s.write_all(&telo).unwrap();
            }
        });
        adresa
    }

    fn vydani(tag: &str, jmeno: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","assets":[
                {{"name":"jiny.deb","size":1,"digest":null,"browser_download_url":"x"}},
                {{"name":"{jmeno}","size":3,"digest":"sha256:ab","browser_download_url":"y"}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn pozna_novou_verzi_a_svuj_soubor() {
        let z = Zpusob::Prenosny;
        let j = z.soubor().unwrap();
        let zkus = |tag: &str, z: &Zpusob| nejnovejsi(&server(vec![(200, vydani(tag, j))]), "0.9.0", z).unwrap();
        let n = zkus("v0.10.0", &z).unwrap();
        assert_eq!((n.verze.as_str(), n.soubor.unwrap().name.as_str()), ("0.10.0", j));
        assert_eq!(zkus("v0.9.0", &z), None);
        assert_eq!(zkus("v0.8.12", &z), None);
        assert_eq!(zkus("v1.0.0", &Zpusob::Stranka).unwrap().soubor, None);
        assert_eq!(nejnovejsi(&server(vec![(404, vec![])]), "0.9.0", &z).unwrap(), None);
        assert!(nejnovejsi(&server(vec![(500, vec![])]), "0.9.0", &z).is_err());
    }

    #[test]
    fn poskozeny_soubor_se_odmitne() {
        let data = vec![7u8; 700_000];
        let otisk: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        let soubor = |url, otisk: Option<String>| Soubor {
            name: String::new(),
            size: 700_000,
            digest: otisk,
            browser_download_url: url,
        };
        let mut posledni = 0.0;
        let s = soubor(server(vec![(200, data.clone())]), Some(format!("sha256:{otisk}")));
        assert!(stahni(&s, &mut |p| posledni = p).unwrap() == data);
        assert_eq!(posledni, 1.0);
        let s = soubor(server(vec![(200, vec![1; 700_000])]), Some(format!("sha256:{otisk}")));
        assert!(stahni(&s, &mut |_| ()).unwrap_err().contains("poškozený"));
        let s = soubor(server(vec![(200, data)]), None);
        assert!(stahni(&s, &mut |_| ()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn appimage_se_vymeni_a_jde_spustit() {
        use std::os::unix::fs::PermissionsExt;
        let c = std::env::temp_dir().join(format!("penknife-test-{}.AppImage", std::process::id()));
        std::fs::write(&c, "stary").unwrap();
        vymen(&Zpusob::AppImage(c.clone()), b"novy").unwrap();
        assert_eq!(std::fs::read(&c).unwrap(), b"novy");
        assert_eq!(std::fs::metadata(&c).unwrap().permissions().mode() & 0o111, 0o111);
        std::fs::remove_file(c).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn program_se_najde_v_archivu() {
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), Default::default()));
        for (j, d) in [("LICENSE", "text"), ("penknife", "program")] {
            let mut h = tar::Header::new_gnu();
            h.set_size(d.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            t.append_data(&mut h, j, d.as_bytes()).unwrap();
        }
        let a = t.into_inner().unwrap().finish().unwrap();
        assert_eq!(rozbal(&a).unwrap(), b"program");
        assert!(rozbal(b"nesmysl").is_err());
    }
}
