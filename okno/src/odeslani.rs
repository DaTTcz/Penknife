//! Dialog odeslání: souhrn, potvrzení, průběh a zastavení v jednom okně.

use std::time::{Duration, Instant};

use eframe::egui::{self, Button, ProgressBar, RichText, Ui};
use jadro::odesilani::{Odesilani, Stav};
use jadro::operace::Operace;

use crate::Okno;
use crate::panely::popis;

/// Dvojklik na předchozí tlačítko nesmí plotr spustit.
const POJISTKA: Duration = Duration::from_millis(600);

pub struct Dialog {
    /// `None` = čeká se, až bude plotr volný.
    odesilani: Option<Odesilani>,
    /// Kterou částí začít, předchozí už plotr udělal.
    od: usize,
    zastaveno: bool,
    /// Od kdy se čeká na potvrzení.
    potvrzeni: Option<Instant>,
}

impl Default for Dialog {
    fn default() -> Self {
        Dialog { odesilani: None, od: 1, zastaveno: false, potvrzeni: None }
    }
}

impl Dialog {
    pub fn bezi(&self) -> bool {
        self.odesilani.as_ref().is_some_and(|o| !o.skoncilo())
    }

    /// Pustí spojení a znovu se zeptá, jakmile bude plotr volný.
    fn znovu(&mut self) {
        let od = self.odesilani.as_ref().map_or(self.od, |o| o.cast);
        *self = Dialog { od, ..Default::default() };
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
        // Plotr se rovnou zeptá, jestli je připravený. Řezat začne až po Spustit.
        if d.odesilani.is_none() && self.plotr.volny() && !self.plotr.otevreno && let Ok(davky) = &self.davky.1 {
            let (davky, probud) = (davky.clone(), ctx.clone());
            let otevri = self.plotr.pujc(&self.nastaveni);
            d.odesilani = Some(Odesilani::spust(otevri, davky, d.od, move || probud.request_repaint()));
        }
        if let Some(o) = &mut d.odesilani {
            o.aktualizuj();
        }
        let ceka = matches!(d.odesilani.as_ref().map(|o| &o.stav), Some(Stav::Potvrzeni { .. }));
        d.potvrzeni = if ceka { d.potvrzeni.or(Some(Instant::now())) } else { None };
        self.plotr.pripraveny = !matches!(d.odesilani.as_ref().map(|o| &o.stav), None | Some(Stav::Pripravuji | Stav::Chyba(_)));

        let mut zavrit = false;
        egui::Modal::new(egui::Id::unique("odeslani")).show(&ctx, |ui| {
            ui.set_width(450.0);
            ui.heading(t!("Odeslat do plotru"));
            ui.add_space(6.0);
            self.souhrn(ui, &mut d);
            ui.add_space(8.0);
            zavrit = prubeh(ui, &mut d, self.plotr.pres_bluetooth());
        });
        if !zavrit {
            self.odeslani = Some(d);
        }
    }

    /// Co se pošle a čím. Zůstává vidět po celou dobu.
    fn souhrn(&mut self, ui: &mut Ui, d: &mut Dialog) {
        let (cast, zmenit) = match &d.odesilani {
            Some(o) => (o.cast, o.cast == 1 && matches!(o.stav, Stav::Potvrzeni { .. }) || matches!(o.stav, Stav::Chyba(_)) && !o.zacalo),
            None => (d.od, false),
        };
        ui.horizontal(|ui| {
            self.plotr.radek_stavu(ui, &self.nastaveni);
            if zmenit && ui.button(t!("Vybrat plotr…")).clicked() {
                d.znovu();
                self.plotr.otevri_okno(&self.ctx);
            }
        });
        if d.odesilani.as_ref().is_none_or(|o| matches!(o.stav, Stav::Potvrzeni { .. } | Stav::Chyba(_))) {
            self.radek_kdeconnect(ui, false);
        }
        ui.add_space(4.0);
        if self.projekt.pocet_podlozek() > 1 {
            ui.strong(t!("Posílá se podložka {0} z {1}", self.projekt.aktivni() + 1, self.projekt.pocet_podlozek()));
        }
        let m = &self.projekt.material;
        ui.label(t!("Materiál: {0}", jadro::jazyk::nazev(&m.nazev)));
        let Ok(davky) = &self.davky.1 else { return };
        for (i, davka) in davky.iter().enumerate() {
            if davky.len() > 1 {
                ui.add_space(4.0);
                let nadpis = t!("Část {0} z {1}", i + 1, davky.len());
                if i + 1 == cast { ui.strong(nadpis) } else { ui.weak(nadpis) };
            }
            for &o in &davka.operace {
                let n = match o {
                    Operace::Rez => Some(m.rez),
                    Operace::Ryha => m.ryha,
                    _ => m.tuzka,
                };
                ui.horizontal(|ui| {
                    ui.label(popis(ui, o));
                    if let Some(n) = n {
                        let text = t!("{0}, síla {1} g, rychlost {2}, průchodů {3}", nastroj(o), n.sila, n.rychlost, n.pruchodu);
                        if i + 1 == cast { ui.label(text) } else { ui.weak(text) };
                    }
                });
            }
        }
        if cast < davky.len() {
            ui.label(t!("Mezi částmi se program zastaví, abys vyměnil nástroj v levém držáku."));
        }
    }
}

/// Co se právě děje a tlačítka. Vrací, jestli se má okno zavřít.
fn prubeh(ui: &mut Ui, d: &mut Dialog, bluetooth: bool) -> bool {
    let Some(o) = &mut d.odesilani else {
        cekani(ui, t!("Čekám na plotr…"));
        ui.add_space(8.0);
        return ui.button(t!("Zrušit")).clicked();
    };
    match &o.stav {
        Stav::Pripravuji => cekani(ui, t!("Ptám se plotru, jestli je připravený…")),
        Stav::Vymena { nastroj: n } => {
            ui.label(t!("Počkej, až plotr dojede. Podložku nech založenou a vyměň nástroj:"));
            ui.strong(nastroj(*n));
        }
        Stav::Potvrzeni { .. } => {
            ui.strong(t!("Plotr je připravený."));
            if o.cast == 1 {
                ui.label(t!("Zkontroluj nástroj, založ podložku a měj ruce mimo vozík."));
            } else {
                ui.label(t!("Zkontroluj nástroj, podložku nech založenou a měj ruce mimo vozík."));
            }
        }
        Stav::Posilam { odeslano, celkem } => {
            ui.add(ProgressBar::new(*odeslano as f32 / (*celkem).max(1) as f32).show_percentage());
            ui.label(t!("Po zastavení plotr dojede, co má v paměti. Okamžitě ho zastaví jen vypínač."));
        }
        Stav::Hotovo => {
            ui.strong(t!("Všechno je odeslané, okno můžeš zavřít."));
            ui.label(t!("Plotr zbytek dojede sám. Podložku vyndej, až se zastaví."));
            // Spojení zůstává otevřené i po zavření okna. Co by plotr udělal bez něj, není ověřené.
            if bluetooth {
                ui.label(t!("Penknife nech do té doby spuštěný a plotr připojený."));
            }
        }
        Stav::Chyba(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
    ui.add_space(8.0);
    let (mut zavrit, mut znovu) = (false, false);
    ui.horizontal(|ui| {
        if o.skoncilo() {
            let b = ui.button(t!("Zavřít"));
            // Enter okno hned zavře, pokud není co opakovat.
            if (o.zacalo || o.stav == Stav::Hotovo) && !b.has_focus() {
                b.request_focus();
            }
            zavrit = b.clicked();
            znovu = matches!(o.stav, Stav::Chyba(_)) && !o.zacalo && ui.button(t!("Zkusit znovu")).clicked();
            return;
        }
        let popis = match (&o.stav, d.zastaveno) {
            (_, true) => t!("Zastavuji…"),
            (Stav::Posilam { .. }, _) => t!("Zastavit"),
            _ => t!("Zrušit"),
        };
        if ui.add_enabled(!d.zastaveno, Button::new(popis)).clicked() {
            o.zastav();
            // Dokud plotr nic nedostal, není na co čekat.
            zavrit = o.cast == 1 && !o.zacalo && !matches!(o.stav, Stav::Posilam { .. });
            d.zastaveno = true;
        }
        if d.zastaveno {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match o.stav {
            Stav::Vymena { .. } if ui.button(t!("Plotr dojel a nástroj je vyměněný")).clicked() => o.pokracuj(),
            Stav::Potvrzeni { .. } => {
                let b = Button::new(RichText::new(t!("Spustit")).size(16.0).strong().color(egui::Color32::WHITE))
                    .fill(egui::Color32::from_rgb(0xc0, 0x20, 0x20))
                    .min_size(egui::vec2(110.0, 32.0));
                let zbyva = d.potvrzeni.map_or(POJISTKA, |p| POJISTKA.saturating_sub(p.elapsed()));
                if !zbyva.is_zero() {
                    ui.ctx().request_repaint_after(zbyva);
                }
                if ui.add_enabled(zbyva.is_zero(), b).clicked() {
                    o.pokracuj();
                }
            }
            _ => {}
        });
    });
    if znovu {
        d.znovu();
    }
    zavrit
}

fn cekani(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}
