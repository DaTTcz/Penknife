//! Pruh nad podložkou: přepínání, přidání a smazání podložek projektu.

use eframe::egui::{Button, Ui};
use jadro::jazyk::nazev;

use crate::Okno;

impl Okno {
    pub fn prepni_podlozku(&mut self, i: usize) {
        if i >= self.projekt.pocet_podlozek() || i == self.projekt.aktivni() {
            return;
        }
        self.opust_podlozku();
        self.projekt.prepni(i);
        // Přepnutí není krok historie a Zpět se má vrátit tam, kde se změna stala.
        self.zapsany.prepni(i);
    }

    /// Dokončí rozdělanou práci, než se ukáže jiná podložka.
    fn opust_podlozku(&mut self) {
        self.dokonci_caru();
        self.vybrane.clear();
        self.cary.1.clear();
        self.projekt.objekty.retain(|o| !o.cary.is_empty()); // prázdný text
        self.zapis_krok();
    }

    pub fn panel_podlozek(&mut self, ui: &mut Ui) {
        let (pocet, aktivni) = (self.projekt.pocet_podlozek(), self.projekt.aktivni());
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            for i in 0..pocet {
                let objektu = self.projekt.na_podlozce(i).len();
                let b = ui.selectable_label(i == aktivni, t!("Podložka {0}: {1}", i + 1, nazev(&self.projekt.material_podlozky(i).nazev)));
                if b.on_hover_text(t!("Objektů: {0}. Přepíná se i Ctrl+PageUp a Ctrl+PageDown.", objektu)).clicked() {
                    self.prepni_podlozku(i);
                }
            }
            if ui.button(t!("Přidat podložku")).clicked() {
                self.opust_podlozku();
                let i = self.projekt.pridej_podlozku();
                self.projekt.prepni(i);
            }
            if pocet > 1 {
                let b = ui.button(t!("Smazat podložku")).on_hover_text(t!("Smaže podložku i s tím, co na ní je. Jde to vrátit."));
                if b.clicked() {
                    self.opust_podlozku();
                    self.projekt.smaz_podlozku(aktivni);
                }
            }
            ui.add_enabled_ui(!self.vybrane.is_empty(), |ui| {
                ui.menu_button(t!("Přesunout výběr"), |ui| {
                    for i in (0..pocet).filter(|i| *i != aktivni) {
                        if ui.add(Button::new(t!("Na podložku {0} ({1})", i + 1, nazev(&self.projekt.material_podlozky(i).nazev)))).clicked() {
                            self.presun_vyber(Some(i));
                        }
                    }
                    if ui.button(t!("Na novou podložku")).clicked() {
                        self.presun_vyber(None);
                    }
                });
            });
        });
        ui.add_space(2.0);
    }

    fn presun_vyber(&mut self, kam: Option<usize>) {
        let v = std::mem::take(&mut self.vybrane);
        self.cary.1.clear();
        let kam = kam.unwrap_or_else(|| self.projekt.pridej_podlozku());
        self.projekt.presun_na_podlozku(|id| v.contains(&id), kam);
        self.info(t!("Přesunuto na podložku {0}.", kam + 1));
    }
}
