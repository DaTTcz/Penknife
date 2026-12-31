//! Otevírání, import a ukládání. Systémové dialogy běží ve vlastním vlákně.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use jadro::projekt::{Objekt, PRIPONA, Projekt, uloz_bezpecne};
use jadro::svg;
use rfd::FileDialog;

use crate::{NAZEV, Okno, PoUlozeni};

enum Vybrano {
    Import(Vec<PathBuf>),
    /// Kresby do vlastních tvarů.
    Tvary(Vec<PathBuf>),
    Otevrit(PathBuf),
    Ulozit(PathBuf),
    Hpgl(PathBuf),
    Nic,
}

pub struct Soubory {
    ctx: egui::Context,
    posli: Sender<Vybrano>,
    prijem: Receiver<Vybrano>,
    otevreny: bool,
}

impl Soubory {
    pub fn nove(ctx: egui::Context) -> Self {
        let (posli, prijem) = channel();
        Soubory { ctx, posli, prijem, otevreny: false }
    }

    fn dialog(&mut self, f: impl FnOnce() -> Option<Vybrano> + Send + 'static) {
        if self.otevreny {
            return;
        }
        self.otevreny = true;
        let (posli, ctx) = (self.posli.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = posli.send(f().unwrap_or(Vybrano::Nic));
            ctx.request_repaint();
        });
    }

    pub fn import(&mut self) {
        self.dialog(|| {
            let d = FileDialog::new()
                .set_title(t!("Import"))
                .add_filter(t!("Kresby a obrázky"), &["svg", "svgz", "png", "jpg", "jpeg", "webp", "bmp", "gif"]);
            d.pick_files().map(Vybrano::Import)
        });
    }

    pub fn tvary(&mut self) {
        self.dialog(|| {
            let d = FileDialog::new().set_title(t!("Přidat do mých tvarů")).add_filter(t!("Kresby SVG"), &["svg", "svgz"]);
            d.pick_files().map(Vybrano::Tvary)
        });
    }

    fn otevrit(&mut self) {
        self.dialog(|| {
            let d = FileDialog::new().set_title(t!("Otevřít projekt")).add_filter(NAZEV, &[PRIPONA]);
            d.pick_file().map(Vybrano::Otevrit)
        });
    }

    fn ulozit(&mut self, jmeno: String) {
        self.dialog(|| {
            let d = FileDialog::new().set_title(t!("Uložit projekt")).add_filter(NAZEV, &[PRIPONA]).set_file_name(jmeno);
            d.save_file().map(|c| Vybrano::Ulozit(s_priponou(c, PRIPONA)))
        });
    }

    pub fn hpgl(&mut self, jmeno: String) {
        self.dialog(|| {
            let d = FileDialog::new().set_title(t!("Uložit HPGL")).add_filter("HPGL", &["hpgl", "plt"]).set_file_name(jmeno);
            d.save_file().map(|c| Vybrano::Hpgl(s_priponou(c, "hpgl")))
        });
    }
}

fn s_priponou(mut c: PathBuf, p: &str) -> PathBuf {
    if c.extension().is_none() {
        c.set_extension(p);
    }
    c
}

fn jmeno(c: &Path) -> String {
    c.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

impl Okno {
    fn jmeno_projektu(&self) -> String {
        self.cesta.as_deref().and_then(Path::file_stem).map_or(t!("projekt").into(), |n| n.to_string_lossy().into_owned())
    }

    pub fn zpracuj_soubory(&mut self) {
        while let Ok(v) = self.soubory.prijem.try_recv() {
            self.soubory.otevreny = false;
            match v {
                Vybrano::Import(c) => c.iter().for_each(|c| self.importuj(c)),
                Vybrano::Tvary(c) => {
                    let nove: Vec<Objekt> = c.iter().filter_map(|c| self.nacti_kresbu(c)).collect();
                    if !nove.is_empty() {
                        self.uprav_moje_tvary(nove);
                    }
                }
                Vybrano::Otevrit(c) => self.otevri_projekt(c),
                Vybrano::Ulozit(c) => self.zapis_projekt(c),
                Vybrano::Hpgl(c) => self.zapis_hpgl(&c),
                Vybrano::Nic => self.otazka = None, // zrušené uložení ruší i zavření
            }
        }
        let pustene: Vec<PathBuf> =
            self.ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if self.odeslani.is_none() {
            pustene.into_iter().for_each(|c| self.otevri_soubor(c));
        }
        let hvezda = if self.zmeneno() { "*" } else { "" };
        let t = format!("{hvezda}{} – {NAZEV}", self.jmeno_projektu());
        if t != self.titulek {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.titulek = t;
        }
    }

    pub fn otevri_soubor(&mut self, c: PathBuf) {
        if c.extension().is_some_and(|p| p.eq_ignore_ascii_case(PRIPONA)) {
            self.zeptej_se(PoUlozeni::Otevrit(Some(c)));
        } else {
            self.importuj(&c);
        }
    }

    fn importuj(&mut self, c: &Path) {
        let j = jmeno(c);
        if !c.extension().is_some_and(|p| p.eq_ignore_ascii_case("svg") || p.eq_ignore_ascii_case("svgz")) {
            return self.vloz_obrazek(&j, c);
        }
        if let Some(o) = self.nacti_kresbu(c) {
            self.vloz(o);
        }
    }

    fn nacti_kresbu(&mut self, c: &Path) -> Option<Objekt> {
        let j = jmeno(c);
        let kresba = std::fs::read(c).map_err(|e| e.to_string()).and_then(|d| svg::nacti(&d));
        match kresba {
            Err(e) => self.chyba(format!("{j}: {e}")),
            Ok(k) => {
                self.upozorneni.extend(k.upozorneni.iter().map(|u| format!("{j}: {u}")));
                let o = Objekt::z_kresby(&j, k.cary);
                if o.is_none() {
                    self.chyba(t!("{0}: v souboru nejsou žádné čáry.", j));
                }
                return o;
            }
        }
        None
    }

    fn otevri_projekt(&mut self, c: PathBuf) {
        match std::fs::read_to_string(&c).map_err(|e| e.to_string()).and_then(|t| Projekt::z_json(&t)) {
            Ok(p) => self.vymen_projekt(p, Some(c)),
            Err(e) => self.chyba(format!("{}: {e}", jmeno(&c))),
        }
    }

    pub fn uloz(&mut self, jako: bool) {
        match self.cesta.clone() {
            Some(c) if !jako => self.zapis_projekt(c),
            _ => self.soubory.ulozit(format!("{}.{PRIPONA}", self.jmeno_projektu())),
        }
    }

    fn zapis_projekt(&mut self, c: PathBuf) {
        match uloz_bezpecne(&c, &self.projekt.do_json()) {
            Ok(()) => {
                self.info(t!("Uloženo: {0}", jmeno(&c)));
                self.ulozeny = self.projekt.clone();
                self.cesta = Some(c);
                if let Some(co) = self.otazka.take() {
                    self.proved(co);
                }
            }
            Err(e) => {
                self.otazka = None;
                self.chyba(format!("{}: {e}", jmeno(&c)));
            }
        }
    }

    pub fn uloz_hpgl(&mut self) {
        let p = &self.projekt;
        let cislo = if p.pocet_podlozek() > 1 { t!("-podlozka-{0}", p.aktivni() + 1) } else { String::new() };
        self.soubory.hpgl(format!("{}{cislo}.hpgl", self.jmeno_projektu()));
    }

    fn zapis_hpgl(&mut self, c: &Path) {
        self.prepocitej();
        let v = match &self.davky.1 {
            Ok(d) => {
                let t: Vec<String> = d.iter().map(|d| d.hpgl()).collect();
                uloz_bezpecne(c, &t.join("\n")).map_err(|e| e.to_string())
            }
            Err(e) => Err(e.clone()),
        };
        match v {
            Ok(()) => self.info(t!("Uloženo: {0}", jmeno(c))),
            Err(e) => self.chyba(e),
        }
    }

    /// Provede hned, nebo se nejdřív zeptá na neuložené změny.
    pub fn zeptej_se(&mut self, co: PoUlozeni) {
        if self.zmeneno() { self.otazka = Some(co) } else { self.proved(co) }
    }

    fn proved(&mut self, co: PoUlozeni) {
        match co {
            PoUlozeni::Zavrit => {
                self.zavrit = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PoUlozeni::Restart => {
                let mut c = std::process::Command::new(self.aktualizace.nova_verze());
                c.args(&self.cesta);
                *self.po_zavreni.lock().unwrap() = Some(c);
                self.proved(PoUlozeni::Zavrit);
            }
            PoUlozeni::Novy => {
                let mut p = Projekt::default();
                p.material = self.projekt.material.clone();
                self.vymen_projekt(p, None);
            }
            PoUlozeni::Otevrit(None) => self.soubory.otevrit(),
            PoUlozeni::Otevrit(Some(c)) => self.otevri_projekt(c),
        }
    }

    pub fn dialog_neulozeno(&mut self, ctx: egui::Context) {
        let Some(co) = self.otazka.clone() else { return };
        if self.soubory.otevreny {
            return; // právě se vybírá, kam uložit
        }
        egui::Modal::new(egui::Id::unique("neulozeno")).show(&ctx, |ui| {
            ui.heading(t!("Projekt má neuložené změny"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t!("Uložit")).clicked() {
                    self.uloz(false);
                }
                if ui.button(t!("Zahodit změny")).clicked() {
                    self.otazka = None;
                    self.proved(co);
                }
                if ui.button(t!("Zrušit")).clicked() {
                    self.otazka = None;
                }
            });
        });
    }

    pub fn hlidej_zavreni(&mut self, ctx: egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.zavrit {
            return;
        }
        if self.odeslani.as_ref().is_some_and(|d| d.bezi()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.chyba(t!("Plotr právě pracuje. Nejdřív úlohu zastav."));
        } else if self.zmeneno() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.otazka = Some(PoUlozeni::Zavrit);
        }
    }
}
