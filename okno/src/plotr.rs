//! Okno Plotr: hledání na USB a přes Bluetooth, připojení a odpojení.
//! Spojení zůstává otevřené a na odesílání úlohy se jen půjčí.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Button, Color32, Ui};
use jadro::bluetooth::{self, Zarizeni};
use jadro::pripojeni::{Pripojeni, Pujceny, Stroj};
use jadro::usb::{self, Nalezeny};

use crate::Okno;
use crate::nastaveni::Nastaveni;

type Spojeni = Box<dyn Stroj>;

/// Jak často se ptát, co je na USB a jestli spojení drží.
const KONTROLA: Duration = Duration::from_secs(1);

#[derive(Default)]
enum Stav {
    #[default]
    Odpojeno,
    Pripojuji(Receiver<Result<Spojeni, String>>),
    Pripojeno(Spojeni),
    /// Spojení má odesílání a po úloze ho vrátí.
    Pujceno(Receiver<Spojeni>),
}

#[derive(Default)]
pub struct Plotr {
    pub otevreno: bool,
    stav: Stav,
    /// K čemu patří `stav`, když není `Odpojeno`.
    cil: Option<Pripojeni>,
    chyba: Option<String>,
    usb: Vec<Nalezeny>,
    kontrola: Option<Instant>,
    hledani: Hledani,
}

/// Plotry s Bluetooth. Hledá se na pozadí.
#[derive(Default)]
struct Hledani {
    bezi: Option<Receiver<Result<Vec<Zarizeni>, String>>>,
    okoli: bool,
    nalezene: Vec<Zarizeni>,
    chyba: Option<String>,
}

impl Hledani {
    /// Bez `okoli` se jen zeptá systému, které plotry zná, a to je hned.
    fn spust(&mut self, okoli: bool, ctx: &egui::Context) {
        let (posli, prijem) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = posli.send(bluetooth::najdi(okoli));
            ctx.request_repaint();
        });
        (self.bezi, self.okoli, self.chyba) = (Some(prijem), okoli, None);
    }

    fn aktualizuj(&mut self) {
        let Some(v) = self.bezi.as_ref().and_then(|p| p.try_recv().ok()) else { return };
        self.bezi = None;
        match v {
            Ok(n) => self.nalezene = n,
            Err(e) => self.chyba = Some(e),
        }
    }

    fn prohledava(&self) -> bool {
        self.bezi.is_some() && self.okoli
    }
}

fn nazev(p: &Pripojeni) -> String {
    match p {
        Pripojeni::Usb(_) => "Smart3, USB".into(),
        Pripojeni::Bluetooth(z) => format!("{}, Bluetooth", z.nazev),
    }
}

fn tentyz(a: &Pripojeni, b: &Pripojeni) -> bool {
    match (a, b) {
        (Pripojeni::Bluetooth(a), Pripojeni::Bluetooth(b)) => a.adresa == b.adresa,
        // Prázdný port je jediný plotr na USB.
        (Pripojeni::Usb(a), Pripojeni::Usb(b)) => a == b || a.is_empty() || b.is_empty(),
        _ => false,
    }
}

/// Zavření přes Bluetooth čeká na rozloučení, okno na něj čekat nemá.
fn zavri(s: Spojeni) {
    std::thread::spawn(move || drop(s));
}

impl Plotr {
    pub fn otevri_okno(&mut self, ctx: &egui::Context) {
        self.otevreno = true;
        self.kontrola = None;
        if self.hledani.bezi.is_none() {
            self.hledani.spust(false, ctx);
        }
    }

    pub fn pripojeny(&self) -> bool {
        matches!(self.stav, Stav::Pripojeno(_))
    }

    /// Může se začít odesílat.
    pub fn volny(&self) -> bool {
        matches!(self.stav, Stav::Pripojeno(_) | Stav::Odpojeno) && !self.hledani.prohledava()
    }

    fn pripoj(&mut self, p: Pripojeni, ctx: &egui::Context) {
        self.odpoj();
        let (posli, prijem) = channel();
        let (ctx, kam) = (ctx.clone(), p.clone());
        std::thread::spawn(move || {
            let v = kam.otevri().and_then(|mut s| s.navaz().map(|_| s));
            // Zrušené připojení nikdo nečeká, spojení se tu hned zavře.
            let _ = posli.send(v);
            ctx.request_repaint();
        });
        (self.stav, self.cil) = (Stav::Pripojuji(prijem), Some(p));
    }

    fn odpoj(&mut self) {
        self.chyba = None;
        if let Stav::Pripojeno(s) = std::mem::take(&mut self.stav) {
            zavri(s);
        }
    }

    /// Spojení pro jednu úlohu: to otevřené, nebo nové na naposledy použitý plotr.
    pub fn pujc(&mut self, n: &Nastaveni) -> impl FnOnce() -> Result<Spojeni, String> + Send + 'static {
        let (zpet, prijem) = channel();
        self.chyba = None;
        let hotove = match std::mem::replace(&mut self.stav, Stav::Pujceno(prijem)) {
            Stav::Pripojeno(s) => Some(s),
            _ => None,
        };
        let cil = match (&hotove, &self.cil) {
            (Some(_), Some(c)) => c.clone(),
            _ => n.pripojeni(),
        };
        self.cil = Some(cil.clone());
        move || {
            let s = hotove.map_or_else(|| cil.otevri(), Ok)?;
            Ok(Box::new(Pujceny::novy(s, zpet)) as Spojeni)
        }
    }

    /// Tečka a jedna věta o tom, co je připojené.
    pub fn radek_stavu(&self, ui: &mut Ui, n: &Nastaveni) -> egui::Response {
        const ZELENA: Color32 = Color32::from_rgb(0x1f, 0x9d, 0x55);
        const ORANZOVA: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x00);
        let posledni = n.pripojeni();
        let p = nazev(self.cil.as_ref().filter(|_| !matches!(self.stav, Stav::Odpojeno)).unwrap_or(&posledni));
        let (barva, text) = match &self.stav {
            Stav::Odpojeno => (Color32::GRAY, t!("Plotr není připojený").into()),
            Stav::Pripojuji(_) => (ORANZOVA, t!("Připojuji {0}…", p)),
            Stav::Pripojeno(_) => (ZELENA, p.clone()),
            Stav::Pujceno(_) => (ORANZOVA, p.clone()),
        };
        let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 18.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0, barva);
        let l = ui.add(egui::Label::new(text).truncate().sense(egui::Sense::click()));
        if matches!(self.stav, Stav::Odpojeno) { l.on_hover_text(t!("Naposledy: {0}", p)) } else { l }
    }
}

impl Okno {
    /// Převezme výsledek připojení a pozná, když se plotr odpojil.
    pub fn hlidej_plotr(&mut self) {
        let p = &mut self.plotr;
        p.hledani.aktualizuj();
        let kdy = p.kontrola.is_none_or(|k| k.elapsed() >= KONTROLA);
        if kdy {
            p.kontrola = Some(Instant::now());
            if p.otevreno {
                p.usb = usb::najdi();
            }
        }
        let mut chyba = None;
        let odpadl = kdy && if let Stav::Pripojeno(s) = &mut p.stav { !s.zije() } else { false };
        p.stav = match std::mem::take(&mut p.stav) {
            Stav::Pripojuji(r) => match r.try_recv() {
                Ok(Ok(s)) => {
                    if let Some(c) = &p.cil {
                        chyba = self.nastaveni.zapamatuj(c).err();
                    }
                    Stav::Pripojeno(s)
                }
                Ok(Err(e)) => {
                    p.chyba = Some(e.clone());
                    chyba = Some(e);
                    Stav::Odpojeno
                }
                Err(TryRecvError::Empty) => Stav::Pripojuji(r),
                Err(TryRecvError::Disconnected) => Stav::Odpojeno,
            },
            Stav::Pujceno(r) => match r.try_recv() {
                Ok(s) => Stav::Pripojeno(s),
                Err(TryRecvError::Empty) => Stav::Pujceno(r),
                Err(TryRecvError::Disconnected) => Stav::Odpojeno,
            },
            Stav::Pripojeno(s) if odpadl => {
                zavri(s);
                let e = t!("Plotr se odpojil.").to_string();
                p.chyba = Some(e.clone());
                chyba = Some(e);
                Stav::Odpojeno
            }
            s => s,
        };
        match p.stav {
            Stav::Pujceno(_) => self.ctx.request_repaint_after(Duration::from_millis(200)),
            Stav::Pripojeno(_) => self.ctx.request_repaint_after(KONTROLA),
            _ if p.otevreno => self.ctx.request_repaint_after(KONTROLA),
            _ => {}
        }
        if let Some(e) = chyba {
            self.chyba(e);
        }
    }

    /// Stav plotru nad tlačítky pro výstup.
    pub fn stav_plotru(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match self.plotr.stav {
                    Stav::Odpojeno => {
                        let cil = self.nastaveni.pripojeni();
                        if ui.button(t!("Připojit")).on_hover_text(nazev(&cil)).clicked() {
                            self.plotr.pripoj(cil, &self.ctx);
                        }
                    }
                    Stav::Pripojuji(_) => {
                        if ui.button(t!("Zrušit")).clicked() {
                            self.plotr.odpoj();
                        }
                    }
                    Stav::Pripojeno(_) => {
                        if ui.button(t!("Odpojit")).clicked() {
                            self.plotr.odpoj();
                        }
                    }
                    Stav::Pujceno(_) => {}
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if self.plotr.radek_stavu(ui, &self.nastaveni).clicked() {
                        self.plotr.otevri_okno(&self.ctx);
                    }
                });
            });
        });
    }

    pub fn dialog_plotr(&mut self, ctx: egui::Context) {
        if !self.plotr.otevreno {
            return;
        }
        let p = &mut self.plotr;
        let mut akce = None;
        let mut zavrit = false;
        let m = egui::Modal::new(egui::Id::unique("plotr")).show(&ctx, |ui| {
            ui.set_width(430.0);
            ui.heading(t!("Plotr"));
            ui.add_space(4.0);
            ui.horizontal(|ui| p.radek_stavu(ui, &self.nastaveni));
            if let Some(e) = &p.chyba {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(8.0);
            ui.strong(t!("USB kabel"));
            let mut usb = p.usb.clone();
            // Napodobenina plotru pro zkoušení bez něj.
            if let Ok(port) = std::env::var("PENKNIFE_PORT") {
                usb.push(Nalezeny { port, potiz: None });
            }
            if usb.is_empty() {
                ui.weak(t!("Žádný plotr tu není. Zapni ho a zapoj kabel, objeví se sám."));
            }
            for n in &usb {
                let jde = n.potiz.is_none();
                radek(ui, p, "Smart3", n.port.trim_start_matches("/dev/usb/"), Pripojeni::Usb(n.port.clone()), jde, &mut akce);
                if let Some(potiz) = &n.potiz {
                    ui.colored_label(ui.visuals().warn_fg_color, potiz.popis());
                    if let Some(prikaz) = potiz.prikaz() {
                        ui.horizontal(|ui| {
                            ui.code(&prikaz);
                            if ui.button(t!("Kopírovat")).clicked() {
                                ui.ctx().copy_text(prikaz);
                            }
                        });
                    }
                }
            }
            ui.add_space(8.0);
            ui.strong("Bluetooth");
            // Naposledy použitý je v seznamu, i když zrovna není v dosahu.
            let h = &p.hledani;
            let zname = self.nastaveni.plotr.iter().filter(|z| h.nalezene.iter().all(|n| n.adresa != z.adresa));
            let vse: Vec<Zarizeni> = zname.chain(&h.nalezene).cloned().collect();
            let hleda = h.prohledava();
            if vse.is_empty() && !hleda && h.chyba.is_none() {
                ui.weak(t!("Zatím žádný plotr neznám. Zapni ho a dej Hledat."));
            }
            for z in vse {
                let posledni = self.nastaveni.plotr.as_ref().is_some_and(|p| p.adresa == z.adresa);
                let popis = if posledni { t!("naposledy použitý") } else { "" };
                radek(ui, p, &z.nazev.clone(), popis, Pripojeni::Bluetooth(z), !hleda, &mut akce);
            }
            if let Some(e) = &p.hledani.chyba {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.horizontal(|ui| {
                // Hledání by rušilo spojení, které přes Bluetooth zrovna běží.
                let bt = matches!(p.cil, Some(Pripojeni::Bluetooth(_))) && !matches!(p.stav, Stav::Odpojeno);
                let b = ui.add_enabled(!hleda && !bt, Button::new(t!("Hledat")));
                if b.on_disabled_hover_text(t!("Nejdřív odpoj plotr, který je připojený přes Bluetooth.")).clicked() {
                    p.hledani.spust(true, &ctx);
                }
                if hleda {
                    ui.spinner();
                    ui.label(t!("Hledám, trvá to asi 10 s…"));
                }
            });
            ui.add_space(10.0);
            zavrit = ui.button(t!("Zavřít")).clicked();
        });
        match akce {
            Some(Akce::Pripojit(c)) => self.plotr.pripoj(c, &ctx),
            Some(Akce::Odpojit) => self.plotr.odpoj(),
            None => {}
        }
        if zavrit || m.should_close() {
            self.plotr.otevreno = false;
        }
    }
}

enum Akce {
    Pripojit(Pripojeni),
    Odpojit,
}

/// Jeden nalezený plotr s tlačítkem.
fn radek(ui: &mut Ui, p: &Plotr, jmeno: &str, popis: &str, cil: Pripojeni, jde: bool, akce: &mut Option<Akce>) {
    let tenhle = p.cil.as_ref().is_some_and(|c| tentyz(c, &cil));
    ui.horizontal(|ui| {
        ui.label(jmeno);
        ui.weak(popis);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &p.stav {
            Stav::Pujceno(_) => {}
            Stav::Pripojeno(_) if tenhle => {
                if ui.button(t!("Odpojit")).clicked() {
                    *akce = Some(Akce::Odpojit);
                }
                ui.label(t!("připojený"));
            }
            Stav::Pripojuji(_) if tenhle => {
                if ui.button(t!("Zrušit")).clicked() {
                    *akce = Some(Akce::Odpojit);
                }
                ui.spinner();
            }
            _ => {
                if ui.add_enabled(jde, Button::new(t!("Připojit"))).clicked() {
                    *akce = Some(Akce::Pripojit(cil));
                }
            }
        });
    });
}
