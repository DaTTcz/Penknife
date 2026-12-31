//! Okno Uspořádat a Vyplnit podložku. Počítá se na pozadí.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui::{self, Button, DragValue, ProgressBar};
use jadro::PODLOZKA_MM;
use jadro::geometrie::Mez;
use jadro::projekt::Objekt;
use jadro::skladani::{self, MEZ_MEZERY, MEZ_OKRAJE, NEJVIC_KUSU, Otaceni, Prubeh};

use crate::Okno;

const OTACENI: [(Otaceni, &str); 3] = [(Otaceni::Ne, klic!("neotáčet")), (Otaceni::Ctvrt, klic!("po 90°")), (Otaceni::Libovolne, klic!("po 15°"))];

enum Vystup {
    /// Podložky, první je aktivní, a co se nevešlo.
    Usporadano(Vec<Vec<Objekt>>, Vec<Vec<Objekt>>),
    Vyplneno(Vec<Vec<Objekt>>),
}

const NEJVIC_PODLOZEK: usize = 20;

struct Beh {
    prubeh: Arc<Prubeh>,
    vystup: Receiver<Option<Vystup>>,
}

impl Drop for Beh {
    fn drop(&mut self) {
        self.prubeh.zrusit.store(true, Relaxed);
    }
}

pub struct Dialog {
    vyplnit: bool,
    jen_vybrane: bool,
    /// Co se nevejde, dát na další podložky.
    na_dalsi: bool,
    beh: Option<Beh>,
    chyba: Option<String>,
}

impl Dialog {
    pub fn usporadat(o: &Okno) -> Self {
        // Jeden vybraný objekt spíš zůstal vybraný z předchozí práce.
        let cast = o.vybrane.len() > 1 && o.vybrane.len() < o.projekt.objekty.len();
        Dialog { vyplnit: false, jen_vybrane: cast, na_dalsi: true, beh: None, chyba: None }
    }

    pub fn vyplnit() -> Self {
        Dialog { vyplnit: true, jen_vybrane: true, na_dalsi: false, beh: None, chyba: None }
    }

    fn spust(&mut self, o: &Okno, ctx: egui::Context) {
        let vybrany = |b: &&Objekt| !self.jen_vybrane || o.vybrane.contains(&b.id);
        let (moje, pevne): (Vec<&Objekt>, Vec<&Objekt>) = o.projekt.objekty.iter().filter(|o| !o.cary.is_empty()).partition(vybrany);
        let (moje, pevne): (Vec<Objekt>, Vec<Objekt>) = (moje.into_iter().cloned().collect(), pevne.into_iter().cloned().collect());
        let (volby, vyplnit, prubeh) = (o.nastaveni.skladani, self.vyplnit, Arc::new(Prubeh::default()));
        let nejvic = if self.na_dalsi { NEJVIC_PODLOZEK } else { 1 };
        let (tx, vystup) = channel();
        self.beh = Some(Beh { prubeh: prubeh.clone(), vystup });
        self.chyba = None;
        std::thread::spawn(move || {
            let v = if vyplnit {
                skladani::vypln(&moje, &pevne, volby, Duration::from_secs(8), &prubeh).map(Vystup::Vyplneno)
            } else {
                skladani::usporadej_na_vic(&moje, &pevne, volby, Duration::from_secs(6), nejvic, &prubeh)
                    .map(|(a, b)| Vystup::Usporadano(a, b))
            };
            let _ = tx.send(v);
            ctx.request_repaint();
        });
    }
}

fn kusu(n: usize) -> String {
    match n {
        1 => t!("1 kus").into(),
        2..=4 => t!("{0} kusy", n),
        _ => t!("{0} kusů", n),
    }
}

impl Okno {
    pub fn dialog_skladani(&mut self, ctx: egui::Context) {
        let Some(mut d) = self.skladani.take() else { return };
        let (mut zavrit, mut spustit) = (false, false);
        let m = egui::Modal::new(egui::Id::unique("skladani")).show(&ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(if d.vyplnit { t!("Vyplnit podložku") } else { t!("Uspořádat na podložku") });
            ui.add_space(4.0);
            ui.weak(if d.vyplnit {
                t!("Namnoží vybrané, kolikrát se na podložku vejde. Ostatní objekty zůstanou na místě.")
            } else {
                t!("Přeskládá objekty co nejtěsněji podle jejich obrysu. Co leží uvnitř jiného objektu nebo ho protíná čarou, zůstane s ním.")
            });
            ui.add_space(8.0);
            if let Some(b) = &d.beh {
                let p = &b.prubeh;
                ui.add(ProgressBar::new(p.tisicin.load(Relaxed) as f32 / 1000.0));
                let n = p.kusu.load(Relaxed);
                ui.label(if n == 0 { t!("Hledám nejlepší rozložení…").into() } else { t!("Zatím se vešlo: {0}", kusu(n)) });
                let podlozka = p.podlozka.load(Relaxed);
                if podlozka > 0 {
                    ui.weak(t!("Zbytek skládám na další podložku ({0}.)", podlozka + 1));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(n > 0, Button::new(t!("Stačí, použít"))).on_hover_text(t!("Skončí s nejlepším rozložením, které zatím našel")).clicked() {
                        p.dost.store(true, Relaxed);
                    }
                    zavrit = ui.button(t!("Zrušit")).clicked();
                });
                ui.ctx().request_repaint_after(Duration::from_millis(80));
                return;
            }
            let v = &mut self.nastaveni.skladani;
            egui::Grid::new("volby skladani").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                let mm = |h, mez| DragValue::new(h).range(mez).speed(0.1).max_decimals(2).suffix(" mm").update_while_editing(false);
                ui.label(t!("Mezera mezi objekty"));
                ui.add(mm(&mut v.mezera, MEZ_MEZERY));
                ui.end_row();
                ui.label(t!("Od okraje podložky"));
                ui.add(mm(&mut v.okraj, MEZ_OKRAJE));
                ui.end_row();
                ui.label(t!("Otáčení"));
                ui.horizontal(|ui| {
                    for (o, popis) in OTACENI {
                        ui.selectable_value(&mut v.otaceni, o, jadro::jazyk::preloz(popis));
                    }
                });
                ui.end_row();
            });
            if !d.vyplnit && !self.vybrane.is_empty() && self.vybrane.len() < self.projekt.objekty.len() {
                ui.checkbox(&mut d.jen_vybrane, t!("Jen vybrané, ostatní nechat na místě"));
            }
            if !d.vyplnit {
                ui.checkbox(&mut d.na_dalsi, t!("Co se nevejde, dát na další podložky"));
            }
            if let Some(e) = &d.chyba {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                spustit = ui.button(if d.vyplnit { t!("Vyplnit") } else { t!("Uspořádat") }).clicked();
                zavrit = ui.button(t!("Zavřít")).clicked();
            });
        });
        if zavrit || d.beh.is_none() && m.should_close() {
            return;
        }
        if spustit {
            if let Err(e) = self.nastaveni.uloz() {
                self.chyba(e);
            }
            d.spust(self, ctx);
        }
        match d.beh.as_ref().map(|b| b.vystup.try_recv()) {
            Some(Ok(Some(v))) => match self.pouzij(v) {
                Ok(t) => {
                    self.info(t);
                    return;
                }
                Err(e) => (d.chyba, d.beh) = (Some(e), None),
            },
            Some(Ok(None)) => return,
            Some(Err(TryRecvError::Disconnected)) => {
                (d.chyba, d.beh) = (Some(t!("Výpočet se nepovedl.").into()), None);
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        self.skladani = Some(d);
    }

    fn pouzij(&mut self, v: Vystup) -> Result<String, String> {
        let mut vymen = |n: Objekt| {
            if let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == n.id) {
                *o = n;
            }
        };
        self.cary.1.clear();
        match v {
            Vystup::Usporadano(vejde, nevejde) => {
                if vejde.iter().all(Vec::is_empty) && !nevejde.is_empty() {
                    return Err(t!("Na podložku se nevejde ani jeden objekt.").into());
                }
                let podlozek = vejde.len();
                let zbylo = nevejde.len();
                vedle_podlozky(nevejde).into_iter().for_each(&mut vymen);
                for (i, objekty) in vejde.into_iter().enumerate() {
                    let ids: Vec<u64> = objekty.iter().map(|o| o.id).collect();
                    objekty.into_iter().for_each(|n| {
                        if let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == n.id) {
                            *o = n;
                        }
                    });
                    if i > 0 {
                        let p = &mut self.projekt;
                        let prazdna = (0..p.pocet_podlozek()).find(|&j| {
                            // Zbytek patří na stejný materiál.
                            j != p.aktivni() && p.na_podlozce(j).is_empty() && *p.material_podlozky(j) == p.material
                        });
                        let kam = prazdna.unwrap_or_else(|| p.pridej_podlozku());
                        p.presun_na_podlozku(|id| ids.contains(&id), kam);
                        self.vybrane.retain(|id| !ids.contains(id));
                    }
                }
                Ok(match zbylo {
                    0 if podlozek == 1 => t!("Uspořádáno, vešlo se všechno.").into(),
                    0 => t!("Uspořádáno, potřebných podložek: {0}. Přepínají se nad podložkou.", podlozek),
                    n => t!("Uspořádáno. Nevešlo se: {0}, leží vpravo vedle podložky.", kusu(n)),
                })
            }
            Vystup::Vyplneno(kopie) => {
                let n = kopie.len();
                let mut kopie = kopie.into_iter();
                let Some(prvni) = kopie.next() else {
                    return Err(t!("Na volné místo se nevejde ani jeden kus.").into());
                };
                prvni.into_iter().for_each(vymen);
                for o in kopie.flatten() {
                    self.projekt.pridej(o);
                }
                let strop = if n >= NEJVIC_KUSU { t!(", víc jich program najednou nepřidá") } else { "" };
                Ok(t!("Na podložce je {0}{1}.", kusu(n), strop))
            }
        }
    }
}

/// Celky, které se nevešly, vyrovná do řad vpravo od podložky.
fn vedle_podlozky(celky: Vec<Vec<Objekt>>) -> Vec<Objekt> {
    const MEZERA: f64 = 10.0;
    let zacatek = PODLOZKA_MM + MEZERA;
    let (mut x, mut y, mut vyska) = (zacatek, 0.0, 0.0f64);
    let mut ven = Vec::new();
    for mut c in celky {
        let Some(m) = c.iter().map(Objekt::mez).reduce(Mez::spoj) else { continue };
        if x > zacatek && x + m.sirka() > zacatek + PODLOZKA_MM {
            (x, y, vyska) = (zacatek, y + vyska + MEZERA, 0.0);
        }
        for o in &mut c {
            o.stred.x += x - m.od.x;
            o.stred.y += y - m.od.y;
        }
        x += m.sirka() + MEZERA;
        vyska = vyska.max(m.vyska());
        ven.extend(c);
    }
    ven
}
