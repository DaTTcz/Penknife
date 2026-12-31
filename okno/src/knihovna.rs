//! Dialog Materiály: vlastní materiály se tu přidávají, upravují a mažou.

use eframe::egui::{self, Button, ScrollArea, TextEdit, Ui};
use jadro::jazyk::nazev;
use jadro::materialy;
use jadro::uloha::Material;

use crate::Okno;
use crate::panely::hodnoty;

/// Upravuje se kopie, do knihovny se dostane až po uložení.
pub struct Dialog {
    radky: Vec<Radek>,
    vybrany: usize,
    hledat: String,
    /// Po přidání se kurzor postaví do názvu.
    do_nazvu: bool,
}

struct Radek {
    m: Material,
    /// Jak je teď v knihovně, `None` = nový.
    puvodni: Option<Material>,
}

impl Dialog {
    pub fn novy(materialy: &[Material], vybrany: &str) -> Dialog {
        Dialog {
            radky: materialy.iter().map(|m| Radek { m: m.clone(), puvodni: Some(m.clone()) }).collect(),
            vybrany: materialy.iter().position(|m| m.nazev == vybrany).unwrap_or(0),
            hledat: String::new(),
            do_nazvu: false,
        }
    }

    fn pridej(&mut self, mut m: Material) {
        // Výchozí název se přeloží, aby kopie neměla půlku názvu česky.
        let zaklad = nazev(&m.nazev).to_string();
        let mut n = 2;
        while self.radky.iter().any(|r| nazev(&r.m.nazev) == nazev(&m.nazev)) {
            m.nazev = format!("{zaklad} {n}");
            n += 1;
        }
        self.radky.push(Radek { m, puvodni: None });
        self.vybrany = self.radky.len() - 1;
        self.hledat.clear();
        self.do_nazvu = true;
    }

    /// Vrátí výchozí materiály, které v seznamu chybí. Ostatní nemění.
    fn dopln_vychozi(&mut self) {
        for m in materialy::vychozi() {
            if self.radky.iter().all(|r| r.m.nazev.trim() != m.nazev) {
                self.radky.push(Radek { m, puvodni: None });
            }
        }
    }

    /// Proč to takhle nejde uložit.
    fn vada(&self) -> Option<String> {
        for (i, r) in self.radky.iter().enumerate() {
            let n = nazev(r.m.nazev.trim());
            if n.is_empty() {
                return Some(t!("Některý materiál nemá název.").into());
            }
            if self.radky[..i].iter().any(|d| nazev(d.m.nazev.trim()) == n) {
                return Some(t!("Název „{0}“ je tu dvakrát.", n));
            }
        }
        None
    }

    fn zmeneno(&self, knihovna: &[Material]) -> bool {
        self.radky.len() != knihovna.len() || self.radky.iter().any(|r| r.puvodni.as_ref() != Some(&r.m))
    }

    fn seznam(&mut self, ui: &mut Ui) {
        ui.set_width(200.0);
        ui.add(TextEdit::singleline(&mut self.hledat).hint_text(t!("Hledat")).desired_width(190.0));
        let hledat = self.hledat.trim().to_lowercase();
        ScrollArea::vertical().max_height(260.0).min_scrolled_height(260.0).auto_shrink(false).show(ui, |ui| {
            for (i, r) in self.radky.iter().enumerate() {
                if nazev(&r.m.nazev).to_lowercase().contains(&hledat) {
                    let b = ui.selectable_label(i == self.vybrany, nazev(&r.m.nazev));
                    if self.do_nazvu && i == self.vybrany {
                        b.scroll_to_me(None);
                    }
                    if b.clicked() {
                        self.vybrany = i;
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button(t!("Přidat")).clicked() {
                self.pridej(Material { nazev: t!("Nový materiál").into(), ..Default::default() });
            }
            if ui.button(t!("Kopie")).on_hover_text(t!("Nový materiál se stejnými hodnotami")).clicked() {
                self.pridej(self.radky[self.vybrany].m.clone());
            }
            if ui.add_enabled(self.radky.len() > 1, Button::new(t!("Smazat"))).clicked() {
                self.radky.remove(self.vybrany);
                self.vybrany = self.vybrany.min(self.radky.len() - 1);
            }
        });
    }
}

/// Políčko s názvem. Výchozí název ukáže v jazyku programu, uloží ho až po přepsání.
pub fn pole_nazvu(ui: &mut Ui, n: &mut String, sirka: f32) -> egui::Response {
    let mut text = nazev(n).to_string();
    let b = ui.add(TextEdit::singleline(&mut text).desired_width(sirka).hint_text(t!("Název")));
    if b.changed() {
        *n = text;
    }
    b
}

impl Okno {
    pub fn dialog_knihovna(&mut self, ctx: egui::Context) {
        let Some(mut d) = self.knihovna.take() else { return };
        let (mut ulozit, mut zavrit) = (false, false);
        egui::Modal::new(egui::Id::unique("knihovna")).show(&ctx, |ui| {
            ui.set_width(520.0);
            ui.heading(t!("Materiály"));
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| d.seznam(ui));
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    // Každý materiál má svá políčka, rozepsané číslo se nepřenese do dalšího.
                    ui.push_id(d.vybrany, |ui| {
                        let m = &mut d.radky[d.vybrany].m;
                        ui.label(t!("Název"));
                        let n = pole_nazvu(ui, &mut m.nazev, 260.0);
                        if std::mem::take(&mut d.do_nazvu) {
                            n.request_focus();
                        }
                        ui.add_space(6.0);
                        hodnoty(ui, m);
                    });
                });
            });
            ui.add_space(8.0);
            let vada = d.vada();
            if let Some(v) = &vada {
                ui.colored_label(ui.visuals().error_fg_color, v);
            }
            ui.horizontal(|ui| {
                ulozit = ui.add_enabled(vada.is_none() && d.zmeneno(&self.materialy), Button::new(t!("Uložit"))).clicked();
                zavrit = ui.button(t!("Zrušit")).clicked();
                ui.add_space(20.0);
                if ui.button(t!("Doplnit výchozí")).on_hover_text(t!("Přidá výchozí materiály, které v seznamu chybí")).clicked() {
                    d.dopln_vychozi();
                }
            });
        });
        if ulozit {
            self.uloz_knihovnu(d);
        } else if !zavrit {
            self.knihovna = Some(d);
        }
    }

    fn uloz_knihovnu(&mut self, mut d: Dialog) {
        for r in &mut d.radky {
            r.m.nazev = r.m.nazev.trim().into();
        }
        // Projekt, který materiál používal beze změny, dostane nové hodnoty taky.
        self.projekt.vymen_materialy(d.radky.iter().filter_map(|r| Some((r.puvodni.as_ref()?, &r.m))));
        self.materialy = d.radky.into_iter().map(|r| r.m).collect();
        self.uloz_materialy();
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn nazvy_jsou_jedinecne() {
        let m = Material::default();
        let knihovna = [m.clone()];
        let mut d = Dialog::novy(&knihovna, "není tu");
        assert!(d.vada().is_none() && !d.zmeneno(&knihovna));
        d.pridej(m.clone());
        d.pridej(m.clone());
        assert_eq!(d.radky[2].m.nazev, "Papír 3");
        assert!(d.vada().is_none() && d.zmeneno(&knihovna));
        d.dopln_vychozi();
        assert_eq!(d.radky.len(), 3 + 30);
        d.radky[1].m.nazev = " Papír ".into();
        assert!(d.vada().unwrap().contains("dvakrát"));
        d.radky[1].m.nazev = " ".into();
        assert!(d.vada().unwrap().contains("nemá název"));
    }
}
