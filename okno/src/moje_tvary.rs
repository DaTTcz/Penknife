//! Vlastní tvary v nabídce: uložení z podložky nebo ze SVG, název a mazání.

use std::path::PathBuf;

use eframe::egui::{self, Button, ScrollArea, Ui};
use jadro::geometrie::bod;
use jadro::jazyk::nazev;
use jadro::moje_tvary;
use jadro::projekt::{Objekt, Zdroj};

use crate::Okno;
use crate::knihovna::pole_nazvu;
use crate::vkladani::{Obrysy, nahled, obrysy};

const SLOUPCU: usize = 10;

pub struct MujTvar {
    objekt: Objekt,
    nahled: Obrysy,
}

impl MujTvar {
    fn novy(objekt: Objekt) -> MujTvar {
        let nahled = obrysy(objekt.tvary().into_iter().map(|t| t.1).collect());
        MujTvar { objekt, nahled }
    }
}

/// Upravuje se kopie, uloží se až tlačítkem.
pub struct Dialog {
    radky: Vec<MujTvar>,
    zmena: bool,
    /// Po přidání se kurzor postaví do posledního názvu.
    do_nazvu: bool,
}

fn cesta() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("penknife").join("tvary.json"))
}

impl Okno {
    /// Čte znovu při každém otevření, tvary mohlo změnit i druhé okno programu.
    pub fn nacti_moje_tvary(&mut self) {
        match cesta().map_or(Ok(vec![]), |c| moje_tvary::nacti(&c)) {
            Ok(t) => self.moje_tvary = t.into_iter().map(MujTvar::novy).collect(),
            Err(e) => self.chyba(e),
        }
    }

    /// Spodní část nabídky Tvary.
    pub fn nabidka_moje_tvary(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(t!("Moje tvary"));
            if ui.button(t!("Přidat ze SVG…")).clicked() {
                self.soubory.tvary();
                ui.close();
            }
            if ui.add_enabled(!self.moje_tvary.is_empty(), Button::new(t!("Upravit…"))).clicked() {
                self.uprav_moje_tvary(vec![]);
                ui.close();
            }
        });
        if self.moje_tvary.is_empty() {
            ui.weak(t!("Uložíš je i z podložky: vyber objekt a vpravo klikni na Přidat do mých tvarů."));
            return;
        }
        let mut vlozit = None;
        ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            egui::Grid::new("moje tvary").spacing([4.0, 4.0]).show(ui, |ui| {
                for (i, t) in self.moje_tvary.iter().enumerate() {
                    if nahled(ui, &t.nahled).on_hover_text(nazev(&t.objekt.nazev)).clicked() {
                        vlozit = Some(t.objekt.clone());
                    }
                    if i % SLOUPCU == SLOUPCU - 1 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some(o) = vlozit {
            self.vloz(o);
            ui.close();
        }
    }

    pub fn tlacitko_do_mych_tvaru(&mut self, ui: &mut Ui) {
        let vybrane: Vec<&Objekt> = self.projekt.objekty.iter().filter(|o| self.vybrane.contains(&o.id)).collect();
        if vybrane.iter().all(|o| o.cary.is_empty()) {
            return;
        }
        ui.add_space(4.0);
        let napoveda = t!("Uloží výběr do nabídky Tvary, aby šel vložit i v jiných projektech");
        if ui.button(t!("Přidat do mých tvarů…")).on_hover_text(napoveda).clicked()
            && let Some(mut o) = moje_tvary::z_vyberu(&self.projekt, &vybrane)
        {
            if let Some(Zdroj::Text(t)) = &o.zdroj {
                o.nazev = t.text.lines().next().unwrap_or_default().trim().into();
            }
            self.uprav_moje_tvary(vec![o]);
        }
    }

    /// Otevře dialog a nové tvary do něj přidá na konec.
    pub fn uprav_moje_tvary(&mut self, nove: Vec<Objekt>) {
        self.nacti_moje_tvary();
        let mut radky = std::mem::take(&mut self.moje_tvary);
        let zmena = !nove.is_empty();
        for mut o in nove {
            if let Some((n, "svg" | "svgz" | "png" | "jpg" | "jpeg")) = o.nazev.rsplit_once('.') {
                o.nazev = n.into();
            }
            o.stred = bod(0.0, 0.0);
            radky.push(MujTvar::novy(o));
        }
        self.dialog_tvaru = Some(Dialog { radky, zmena, do_nazvu: zmena });
    }

    pub fn dialog_moje_tvary(&mut self, ctx: egui::Context) {
        let Some(mut d) = self.dialog_tvaru.take() else { return };
        let (mut ulozit, mut zavrit) = (false, false);
        egui::Modal::new(egui::Id::unique("moje tvary")).show(&ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(t!("Moje tvary"));
            ui.add_space(6.0);
            let (mut smazat, posledni) = (None, d.radky.len().saturating_sub(1));
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                for (i, t) in d.radky.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        nahled(ui, &t.nahled);
                        let n = pole_nazvu(ui, &mut t.objekt.nazev, 270.0);
                        d.zmena |= n.changed();
                        if i == posledni && std::mem::take(&mut d.do_nazvu) {
                            n.request_focus();
                            n.scroll_to_me(None);
                        }
                        if ui.button(t!("Smazat")).clicked() {
                            smazat = Some(i);
                        }
                    });
                }
                if d.radky.is_empty() {
                    ui.weak(t!("Žádné tvary."));
                }
            });
            if let Some(i) = smazat {
                d.radky.remove(i);
                d.zmena = true;
            }
            ui.add_space(8.0);
            let vada = d.radky.iter().any(|t| t.objekt.nazev.trim().is_empty());
            if vada {
                ui.colored_label(ui.visuals().error_fg_color, t!("Některý tvar nemá název."));
            }
            ui.horizontal(|ui| {
                ulozit = ui.add_enabled(d.zmena && !vada, Button::new(t!("Uložit"))).clicked();
                zavrit = ui.button(t!("Zrušit")).clicked();
            });
        });
        if ulozit {
            let tvary: Vec<Objekt> = d.radky.iter().map(|t| t.objekt.clone()).collect();
            let v = cesta().ok_or(t!("Nenašel jsem složku pro nastavení.").into()).and_then(|c| moje_tvary::uloz(&c, &tvary));
            match v {
                Ok(()) => {
                    self.moje_tvary = d.radky;
                    self.info(t!("Moje tvary jsou uložené v nabídce Tvary."));
                }
                Err(e) => {
                    self.chyba(e);
                    self.dialog_tvaru = Some(d);
                }
            }
        } else if zavrit {
            self.nacti_moje_tvary();
        } else {
            self.dialog_tvaru = Some(d);
        }
    }
}
