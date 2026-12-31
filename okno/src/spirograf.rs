//! Okno Spirograf: výběr koleček s náhledem a vložení na podložku.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::OnceLock;

use eframe::egui::{self, DragValue, Grid, Sense, Shape, Slider, Stroke, Ui};
use jadro::geometrie::{Transformace, bod};
use jadro::jazyk::preloz;
use jadro::operace::Operace;
use jadro::projekt::{Objekt, Zdroj};
use jadro::tvary::{Druh, MEZ_DIRKY, MEZ_PRSTENCE, SPIROGRAFY, Spirograf};

use crate::Okno;
use crate::platno::barva_operace;
use crate::vkladani::{Obrysy, nahled_tenky, obrysy, obrysy_do};

const NAHLED: f32 = 280.0;

pub struct Dialog {
    druh: Spirograf,
    sirka: f64,
    operace: Operace,
    /// Počítá se jen po změně.
    nahled: Option<(Spirograf, Obrysy)>,
}

impl Default for Dialog {
    fn default() -> Self {
        Dialog { druh: SPIROGRAFY[3].1, sirka: 80.0, operace: Operace::Tuzka, nahled: None }
    }
}

fn tvary(s: Spirograf) -> Vec<jadro::geometrie::Tvar> {
    let d = Druh::Spirograf(s);
    d.cesta(100.0, 100.0 * d.pomer().unwrap_or(1.0)).tvary(&Transformace::posun(bod(0.0, 0.0)))
}

fn predvolby() -> &'static [Obrysy] {
    static N: OnceLock<Vec<Obrysy>> = OnceLock::new();
    N.get_or_init(|| SPIROGRAFY.iter().map(|s| obrysy(tvary(s.1))).collect())
}

fn nahodny() -> Spirograf {
    let (stav, mut i) = (RandomState::new(), 0u64);
    Spirograf::nahodny(|| {
        i += 1;
        let mut h = stav.build_hasher();
        h.write_u64(i);
        (h.finish() >> 11) as f64 / (1u64 << 53) as f64
    })
}

pub fn varovani(ui: &mut Ui) {
    let b = ui.visuals().warn_fg_color;
    ui.colored_label(b, t!("Čára se mnohokrát kříží. Nůž by materiál rozřezal na kousky, hodí se spíš tužka."));
}

/// Nastavení koleček, stejné v okně i u vloženého objektu.
pub fn nastaveni(ui: &mut Ui, s: &mut Spirograf) {
    Grid::new("spirograf").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
        ui.label(t!("Zubů prstence"));
        ui.add(Slider::new(&mut s.prstenec, MEZ_PRSTENCE));
        ui.end_row();
        ui.label(t!("Zubů kolečka"));
        let mez = s.mez_kolecka();
        ui.add(Slider::new(&mut s.kolecko, mez));
        ui.end_row();
        ui.label(t!("Dírka"));
        let mut procent = (s.dirka * 100.0).round();
        let mez = MEZ_DIRKY.start() * 100.0..=MEZ_DIRKY.end() * 100.0;
        let b = ui.add(Slider::new(&mut procent, mez).step_by(1.0).max_decimals(0).suffix(" %"));
        if b.on_hover_text(t!("Jak daleko od středu kolečka je tužka. Blíž k okraji jsou cípy výraznější.")).changed() {
            s.dirka = procent / 100.0;
        }
        ui.end_row();
        ui.label(t!("Kolečko"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut s.vne, false, t!("uvnitř"));
            ui.selectable_value(&mut s.vne, true, t!("vně"));
        });
        ui.end_row();
    });
    ui.horizontal(|ui| {
        if ui.button(t!("Náhodně")).clicked() {
            *s = nahodny();
        }
        ui.weak(t!("Cípů: {0}, oběhů: {1}", s.cipu(), s.obehu()));
    });
    *s = s.v_mezich();
}

impl Okno {
    pub fn dialog_spirograf(&mut self, ctx: egui::Context) {
        let Some(mut d) = self.spirograf.take() else { return };
        let (mut vlozit, mut zavrit) = (false, false);
        let m = egui::Modal::new(egui::Id::unique("spirograf")).show(&ctx, |ui| {
            ui.set_width(600.0);
            ui.heading(t!("Spirograf"));
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                if d.nahled.as_ref().is_none_or(|n| n.0 != d.druh) {
                    d.nahled = Some((d.druh, obrysy_do(tvary(d.druh), NAHLED - 24.0)));
                }
                let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(NAHLED), Sense::hover());
                ui.painter().rect_filled(r, 4.0, egui::Color32::from_rgb(0xfc, 0xfc, 0xf8));
                for (o, _) in d.nahled.iter().flat_map(|n| &n.1) {
                    let body = o.iter().map(|b| r.center() + *b).collect();
                    ui.painter().add(Shape::closed_line(body, Stroke::new(1.0, barva_operace(Some(d.operace)))));
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    Grid::new("predvolby").spacing([4.0, 4.0]).show(ui, |ui| {
                        for (i, ((nazev, s), o)) in SPIROGRAFY.iter().zip(predvolby()).enumerate() {
                            if nahled_tenky(ui, o, 0.5).on_hover_text(preloz(nazev)).clicked() {
                                d.druh = *s;
                            }
                            if i % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
                    ui.add_space(4.0);
                    nastaveni(ui, &mut d.druh);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(t!("Šířka"));
                        ui.add(DragValue::new(&mut d.sirka).range(10.0..=300.0).speed(0.5).max_decimals(1).suffix(" mm"));
                    });
                    ui.horizontal(|ui| {
                        for (o, popis) in [(Operace::Tuzka, t!("tužka")), (Operace::Ryha, t!("rýha")), (Operace::Rez, t!("řez"))] {
                            ui.selectable_value(&mut d.operace, o, popis);
                        }
                    });
                    if d.operace == Operace::Rez {
                        varovani(ui);
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                vlozit = ui.button(t!("Vložit na podložku")).clicked();
                zavrit = ui.button(t!("Zavřít")).clicked();
            });
        });
        if vlozit {
            let druh = Druh::Spirograf(d.druh);
            let vyska = d.sirka * druh.pomer().unwrap_or(1.0);
            self.vloz(Objekt::ze_zdroje("Spirograf", Zdroj::Tvar { druh, sirka: d.sirka, vyska }, d.operace));
        } else if !zavrit && !m.should_close() {
            self.spirograf = Some(d);
        }
    }
}
