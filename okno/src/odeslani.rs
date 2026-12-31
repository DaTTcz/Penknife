//! Dialog odeslání: připojení, souhrn, potvrzení, průběh a zastavení.

use eframe::egui::{self, Button, ProgressBar, RichText, Ui};
use jadro::odesilani::{Odesilani, Stav};
use jadro::operace::Operace;

use crate::Okno;
use crate::panely::popis;

#[derive(Default)]
pub struct Dialog {
    odesilani: Option<Odesilani>,
    zastaveno: bool,
}

impl Dialog {
    pub fn bezi(&self) -> bool {
        self.odesilani.as_ref().is_some_and(|o| !o.skoncilo())
    }
}

fn nastroj(o: Operace) -> &'static str {
    match o {
        Operace::Rez => t!("pravý držák: nůž"),
        Operace::Ryha => t!("levý držák: rýhovací hrot"),
        Operace::Tuzka => t!("levý držák: tužka nebo pero"),
        Operace::Nic => "",
    }
}

impl Okno {
    pub fn dialog_odeslani(&mut self, ctx: egui::Context) {
        let Some(mut d) = self.odeslani.take() else { return };
        if let Some(o) = &mut d.odesilani {
            o.aktualizuj();
        }
        let mut zavrit = false;
        egui::Modal::new(egui::Id::unique("odeslani")).show(&ctx, |ui| {
            ui.set_width(430.0);
            ui.heading(t!("Odeslat do plotru"));
            ui.add_space(6.0);
            match &mut d.odesilani {
                None => zavrit = self.souhrn(ui, &mut d.odesilani),
                Some(o) => zavrit = prubeh(ui, o, &mut d.zastaveno),
            }
        });
        if !zavrit {
            self.odeslani = Some(d);
        }
    }

    fn souhrn(&mut self, ui: &mut Ui, odesilani: &mut Option<Odesilani>) -> bool {
        ui.horizontal(|ui| {
            self.plotr.radek_stavu(ui, &self.nastaveni);
            if ui.button(t!("Vybrat plotr…")).clicked() {
                self.plotr.otevri_okno(&self.ctx);
            }
        });
        ui.add_space(6.0);
        let Ok(davky) = &self.davky.1 else { return true };
        let m = &self.projekt.material;
        if self.projekt.pocet_podlozek() > 1 {
            ui.strong(t!("Posílá se podložka {0} z {1}", self.projekt.aktivni() + 1, self.projekt.pocet_podlozek()));
        }
        ui.label(t!("Materiál: {0}", jadro::jazyk::nazev(&m.nazev)));
        for (i, d) in davky.iter().enumerate() {
            if davky.len() > 1 {
                ui.add_space(4.0);
                ui.strong(t!("Část {0}", i + 1));
            }
            for &o in &d.operace {
                let n = match o {
                    Operace::Rez => Some(m.rez),
                    Operace::Ryha => m.ryha,
                    _ => m.tuzka,
                };
                ui.horizontal(|ui| {
                    ui.label(popis(ui, o));
                    if let Some(n) = n {
                        ui.label(t!("{0}, síla {1} g, rychlost {2}, průchodů {3}", nastroj(o), n.sila, n.rychlost, n.pruchodu));
                    }
                });
            }
        }
        if davky.len() > 1 {
            ui.label(t!("Mezi částmi se program zastaví, abys vyměnil nástroj v levém držáku."));
        }
        ui.add_space(6.0);
        ui.label(t!("Založ podložku a připrav nástroje. Teď se program jen zeptá plotru, jestli je připravený, řezat začne až po dalším potvrzení."));
        ui.add_space(8.0);
        let mut zavrit = false;
        ui.horizontal(|ui| {
            let popis = if self.plotr.pripojeny() { t!("Pokračovat") } else { t!("Připojit a pokračovat") };
            if ui.add_enabled(self.plotr.volny(), Button::new(popis)).clicked() {
                let (ctx, davky) = (self.ctx.clone(), davky.clone());
                let otevri = self.plotr.pujc(&self.nastaveni);
                *odesilani = Some(Odesilani::spust(otevri, davky, move || ctx.request_repaint()));
            }
            zavrit = ui.button(t!("Zavřít")).clicked();
        });
        zavrit
    }
}

fn prubeh(ui: &mut Ui, o: &mut Odesilani, zastaveno: &mut bool) -> bool {
    if o.casti > 1 {
        ui.strong(t!("Část {0} z {1}", o.cast, o.casti));
    }
    match o.stav.clone() {
        Stav::Pripravuji => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t!("Ptám se plotru, jestli je připravený…"));
            });
        }
        Stav::Vymena { nastroj: n } => {
            ui.label(t!("Počkej, až plotr dojede. Podložku nech založenou a vyměň nástroj:"));
            ui.strong(nastroj(n));
            ui.add_space(8.0);
            if ui.button(t!("Plotr dojel a nástroj je vyměněný")).clicked() {
                o.pokracuj();
            }
        }
        Stav::Potvrzeni { operace } => {
            ui.label(t!("Plotr je připravený. Zkontroluj:"));
            for op in operace {
                ui.label(format!("•  {}", nastroj(op)));
            }
            ui.label(t!("•  podložka je založená a ruce máš mimo vozík"));
            ui.add_space(8.0);
            let b = Button::new(RichText::new(t!("Spustit")).strong().color(egui::Color32::WHITE))
                .fill(egui::Color32::from_rgb(0xc0, 0x20, 0x20));
            // Vpravo, aby ho nespustil dvojklik na předchozí tlačítko.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.add(b).clicked() {
                    o.pokracuj();
                }
            });
        }
        Stav::Posilam { odeslano, celkem } => {
            ui.add(ProgressBar::new(odeslano as f32 / celkem.max(1) as f32).show_percentage());
            ui.label(t!("Po zastavení plotr dojede, co má v paměti. Okamžitě ho zastaví jen vypínač."));
        }
        Stav::Hotovo => {
            ui.label(t!("Všechno je odeslané. Plotr může ještě chvíli jet. Tohle okno zavři a podložku vyndej, až se zastaví."));
        }
        Stav::Chyba(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
    ui.add_space(8.0);
    if o.skoncilo() {
        return ui.button(t!("Zavřít")).clicked();
    }
    let popis = match (&o.stav, *zastaveno) {
        (_, true) => t!("Zastavuji…"),
        (Stav::Posilam { .. }, _) => t!("Zastavit"),
        _ => t!("Zrušit"),
    };
    if ui.add_enabled(!*zastaveno, Button::new(popis)).clicked() {
        o.zastav();
        *zastaveno = true;
    }
    false
}
