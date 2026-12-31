//! Upozornění, že KDE Connect ruší Bluetooth, a jeho vypnutí tlačítkem.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Button, Ui};
use serde::{Deserialize, Serialize};

use crate::Okno;

const KONTROLA: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Volba {
    #[default]
    Nerozhodnuto,
    /// Vypnul ho Penknife, tak ho nabídne zase zapnout.
    Vypnuto,
    /// Uživatel ho přes Bluetooth používá.
    Nechat,
}

type Vysledek = (Option<bool>, Result<(), String>);

#[derive(Default)]
pub struct KdeConnect {
    /// `None` = neběží nebo nejde zjistit.
    zapnute: Option<bool>,
    dotaz: Option<Receiver<Vysledek>>,
    kontrola: Option<Instant>,
    chyba: Option<String>,
}

#[cfg(unix)]
fn proved(zmena: Option<bool>) -> Vysledek {
    let v = zmena.map_or(Ok(()), jadro::kdeconnect::nastav);
    (jadro::kdeconnect::zapnute(), v)
}

#[cfg(not(unix))]
fn proved(_: Option<bool>) -> Vysledek {
    (None, Ok(()))
}

impl KdeConnect {
    /// Zeptá se, jak na tom KDE Connect je, předtím ho případně přepne.
    fn spust(&mut self, zmena: Option<bool>, ctx: &egui::Context) {
        let (posli, prijem) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = posli.send(proved(zmena));
            ctx.request_repaint();
        });
        (self.dotaz, self.kontrola) = (Some(prijem), Some(Instant::now()));
    }
}

impl Okno {
    /// Kontroluje se, jen když jde o plotr přes Bluetooth.
    pub fn hlidej_kdeconnect(&mut self) {
        let k = &mut self.kdeconnect;
        if let Some((zapnute, v)) = k.dotaz.as_ref().and_then(|d| d.try_recv().ok()) {
            k.dotaz = None;
            k.zapnute = zapnute;
            if let Err(e) = v {
                k.chyba = Some(e);
            }
        }
        let treba = cfg!(unix) && (self.nastaveni.bluetooth || self.plotr.otevreno);
        if treba && k.dotaz.is_none() && k.kontrola.is_none_or(|t| t.elapsed() >= KONTROLA) {
            k.spust(None, &self.ctx);
        }
    }

    /// Ruší teď KDE Connect plotr a uživatel to ještě neodbyl?
    pub fn kdeconnect_rusi(&self) -> bool {
        self.kdeconnect.zapnute == Some(true) && self.nastaveni.bluetooth && self.nastaveni.kdeconnect != Volba::Nechat
    }

    /// Vysvětlení a tlačítka. V okně Plotr (`vse`) i po odbytí, aby šlo rozhodnutí změnit.
    pub fn radek_kdeconnect(&mut self, ui: &mut Ui, vse: bool) {
        let volba = self.nastaveni.kdeconnect;
        let mut nova = None;
        match self.kdeconnect.zapnute {
            Some(true) if vse || self.kdeconnect_rusi() => {
                let ceka = self.kdeconnect.dotaz.is_some();
                let text = t!("KDE Connect pořád hledá zařízení přes Bluetooth. Spojení s plotrem kvůli tomu může spadnout i uprostřed řezu. Když mu Bluetooth vypneš, přes Wi-Fi bude fungovat dál.");
                if volba == Volba::Nechat { ui.weak(text) } else { ui.colored_label(ui.visuals().warn_fg_color, text) };
                ui.horizontal(|ui| {
                    if ui.add_enabled(!ceka, Button::new(t!("Vypnout Bluetooth v KDE Connect"))).clicked() {
                        nova = Some(Volba::Vypnuto);
                    }
                    if volba != Volba::Nechat && ui.button(t!("Nechat zapnuté")).clicked() {
                        nova = Some(Volba::Nechat);
                    }
                });
            }
            Some(false) if vse && volba == Volba::Vypnuto => {
                ui.horizontal(|ui| {
                    ui.weak(t!("KDE Connect má Bluetooth vypnuté."));
                    if ui.add_enabled(self.kdeconnect.dotaz.is_none(), Button::new(t!("Zase zapnout"))).clicked() {
                        nova = Some(Volba::Nechat);
                    }
                });
            }
            _ => {}
        }
        if let Some(e) = &self.kdeconnect.chyba {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        let Some(v) = nova else { return };
        self.kdeconnect.chyba = None;
        let zapnout = v == Volba::Nechat;
        if self.kdeconnect.zapnute != Some(zapnout) {
            self.kdeconnect.spust(Some(zapnout), &self.ctx);
        }
        self.nastaveni.kdeconnect = v;
        if let Err(e) = self.nastaveni.uloz() {
            self.chyba(e);
        }
    }
}
