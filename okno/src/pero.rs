//! Pero: kreslení rovných čar klikáním a posouvání jejich bodů.

use std::collections::BTreeSet;

use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Stroke, Ui, vec2};
use jadro::geometrie::{Bod, bod};
use jadro::operace::Operace;
use jadro::projekt::{Lomena, Objekt, Zdroj};

use crate::Okno;
use crate::panely::popis;
use crate::platno::{Pohled, VYBER, barva_operace, nejblizsi_na_care};

pub struct Pero {
    pub zapnute: bool,
    operace: Operace,
    /// Rozkreslená čára.
    pub body: Vec<Bod>,
    /// Operace hotových úseků rozkreslené čáry.
    typy: Vec<Operace>,
    /// Naposledy dokreslená čára a její úseky. Volba operace platí i pro ně.
    posledni: Option<(u64, BTreeSet<usize>)>,
    k_objektum: bool,
}

impl Default for Pero {
    fn default() -> Self {
        Pero { zapnute: false, operace: Operace::Rez, body: vec![], typy: vec![], posledni: None, k_objektum: true }
    }
}

impl Pero {
    pub fn vrat_bod(&mut self) -> bool {
        self.typy.pop();
        self.body.pop().is_some()
    }
}

/// Bod ve směru násobku 45° od `od`.
pub fn vyrovnej(od: Bod, b: Bod) -> Bod {
    let krok = std::f64::consts::FRAC_PI_4;
    let u = (od.smer_k(b) / krok).round() * krok;
    let d = (b.x - od.x) * u.cos() + (b.y - od.y) * u.sin();
    bod(od.x + d * u.cos(), od.y + d * u.sin())
}

/// Nejbližší průsečík hlavních a vedlejších čar mřížky.
pub fn na_mrizku(b: Bod, roztece: [f64; 2]) -> Bod {
    let osa = |x: f64| {
        let [h, v] = roztece.map(|r| (x / r).round() * r);
        if (h - x).abs() <= (v - x).abs() { h } else { v }
    };
    bod(osa(b.x), osa(b.y))
}

/// Shift drží směr od `od`, Ctrl přichytí k mřížce. S oběma zůstane směr a
/// délka skončí na čáře mřížky.
pub fn s_klavesami(od: Option<Bod>, b: Bod, shift: bool, ctrl: bool, roztece: [f64; 2]) -> Option<Bod> {
    match od.filter(|_| shift) {
        None => ctrl.then(|| na_mrizku(b, roztece)),
        Some(od) => {
            let v = vyrovnej(od, b);
            if !ctrl {
                return Some(v);
            }
            let (m, dx, dy) = (na_mrizku(v, roztece), v.x - od.x, v.y - od.y);
            if dx.abs() < 1e-9 {
                return Some(bod(od.x, m.y));
            }
            Some(bod(m.x, od.y + dy / dx * (m.x - od.x)))
        }
    }
}

impl Okno {
    /// Roh nebo hrana některého objektu poblíž. Rohy mají přednost.
    pub fn prichyt(&mut self, b: Bod, blizko: f64, bez: Option<u64>) -> Option<Bod> {
        let Okno { projekt, platno, .. } = self;
        let (mut roh, mut hrana) = (None, None);
        let zkus = |kam: &mut Option<(f64, Bod)>, c: Bod, mez: f64| {
            let d = b.vzdalenost(c);
            if d <= mez && kam.is_none_or(|k| d < k.0) {
                *kam = Some((d, c));
            }
        };
        for o in projekt.objekty.iter().filter(|o| Some(o.id) != bez) {
            for (_, t) in &platno.obrys(o).tvary {
                let n = t.body.len();
                for i in 0..n {
                    // Body uvnitř křivek nejsou rohy.
                    let pred = if i > 0 { t.rovne.get(i - 1) } else { t.rovne.last() };
                    if t.rovne.get(i) == Some(&true) || pred == Some(&true) {
                        zkus(&mut roh, t.body[i], blizko * 1.6);
                    }
                }
                if let Some(c) = nejblizsi_na_care(b, t) {
                    zkus(&mut hrana, c, blizko);
                }
            }
        }
        roh.or(hrana).map(|k: (f64, Bod)| k.1)
    }

    /// Kam by padl další bod a jestli je přichycený.
    fn dalsi_bod(&mut self, ui: &egui::Ui, m: Pos2, p: &Pohled) -> (Bod, bool) {
        let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        let (b, blizko) = (p.z(m), p.mm(6.0));
        if self.pero.body.len() >= 3 && b.vzdalenost(self.pero.body[0]) < p.mm(10.0) {
            return (self.pero.body[0], true);
        }
        if let Some(c) = s_klavesami(self.pero.body.last().copied(), b, shift, ctrl, self.nastaveni.roztece()) {
            return (c, ctrl);
        }
        let k_objektum = self.pero.k_objektum;
        match self.prichyt(b, blizko, None).filter(|_| k_objektum) {
            Some(c) => (c, true),
            None => (b, false),
        }
    }

    pub fn mys_pera(&mut self, ui: &egui::Ui, odezva: &egui::Response, p: &Pohled) {
        let Some(m) = odezva.hover_pos().filter(|m| p.plocha.contains(*m)) else { return };
        ui.set_cursor_icon(CursorIcon::Crosshair);
        if odezva.double_clicked_by(PointerButton::Primary) {
            self.dokonci_caru();
        } else if ui.input(|i| i.pointer.primary_pressed()) {
            let (b, _) = self.dalsi_bod(ui, m, p);
            if self.pero.body.len() >= 3 && b == self.pero.body[0] {
                self.zapis_caru(true);
            } else if self.pero.body.last().is_none_or(|l| l.vzdalenost(b) > p.mm(3.0)) {
                if self.pero.body.is_empty() {
                    self.vybrane.clear();
                    self.pero.posledni = None;
                    self.pero.typy.clear();
                } else {
                    self.pero.typy.push(self.pero.operace);
                }
                self.pero.body.push(b);
            }
        }
    }

    /// Otevřená čára končí posledním bodem, samotný bod se zahodí.
    pub fn dokonci_caru(&mut self) {
        if self.pero.body.len() >= 2 {
            self.zapis_caru(false);
        }
        self.pero.body.clear();
    }

    fn zapis_caru(&mut self, uzavrena: bool) {
        let mut typy = std::mem::take(&mut self.pero.typy);
        if uzavrena {
            typy.push(self.pero.operace);
        }
        let l = Lomena { body: std::mem::take(&mut self.pero.body), uzavrena };
        let (id, useky) = self.projekt.pridej_caru(l, &typy);
        self.pero.posledni = Some((id, useky));
        self.vybrane = [id].into();
    }

    pub fn prepni_pero(&mut self) {
        self.nahled = false;
        if self.pero.zapnute {
            self.vypni_pero();
        } else {
            self.vybrane.clear();
            self.pero.zapnute = true;
        }
    }

    pub fn vypni_pero(&mut self) {
        self.dokonci_caru();
        self.pero.zapnute = false;
        self.pero.posledni = None;
    }

    /// Klávesy při kreslení. Vrací `true`, když si klávesu pero vzalo.
    pub fn klavesy_pera(&mut self, ctx: &egui::Context) -> bool {
        use egui::{Key, Modifiers as M};
        if !self.pero.zapnute {
            return false;
        }
        let z = |k| ctx.input_mut(|i| i.consume_key(M::NONE, k));
        let kresli = !self.pero.body.is_empty();
        if kresli && (z(Key::Backspace) || z(Key::Delete)) {
            self.pero.vrat_bod();
            return true;
        }
        if z(Key::Enter) {
            self.dokonci_caru();
            return true;
        }
        if z(Key::Escape) {
            if kresli { self.dokonci_caru() } else { self.vypni_pero() }
            return true;
        }
        false
    }

    pub fn kresli_pero(&mut self, k: &egui::Painter, p: &Pohled, ui: &egui::Ui, hover: Option<Pos2>) {
        let barva = barva_operace(Some(self.pero.operace));
        let dalsi = hover.filter(|m| p.plocha.contains(*m)).map(|m| self.dalsi_bod(ui, m, p));
        let body: Vec<Pos2> = self.pero.body.iter().map(|&b| p.na(b)).collect();
        for (u, &t) in body.windows(2).zip(&self.pero.typy) {
            k.line_segment([u[0], u[1]], Stroke::new(2.0, barva_operace(Some(t))));
        }
        for (i, b) in body.iter().enumerate() {
            bodik(k, *b, i == 0);
        }
        let Some((b, prichyceny)) = dalsi else { return };
        let m = p.na(b);
        if prichyceny {
            k.circle_stroke(m, 7.0, Stroke::new(2.0, VYBER));
        }
        if let Some(&od) = self.pero.body.last() {
            k.line_segment([p.na(od), m], Stroke::new(2.0, barva));
            let uhel = -od.smer_k(b).to_degrees();
            let t = format!("{:.1} mm  {:.0}°", od.vzdalenost(b), if uhel.abs() < 0.5 { 0.0 } else { uhel });
            let g = k.layout_no_wrap(t, FontId::proportional(13.0), Color32::WHITE);
            let r = Align2::LEFT_TOP.anchor_size(m + vec2(14.0, 14.0), g.size());
            k.rect_filled(r.expand(4.0), 3.0, Color32::from_black_alpha(190));
            k.galley(r.min, g, Color32::WHITE);
        }
    }

    /// Část pravého panelu, když je pero v ruce.
    pub fn cast_pero(&mut self, ui: &mut Ui) {
        ui.heading(t!("Pero"));
        ui.horizontal(|ui| {
            ui.label(t!("Čára bude"));
            let mut nova = self.pero.operace;
            for o in [Operace::Rez, Operace::Ryha, Operace::Tuzka] {
                ui.selectable_value(&mut nova, o, popis(ui, o));
            }
            if nova != self.pero.operace {
                self.pero.operace = nova;
                if let Some((id, useky)) = &self.pero.posledni
                    && let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == *id)
                {
                    o.nastav_cary(useky, nova);
                }
            }
        });
        let napoveda = if self.pero.body.is_empty() {
            t!("Klikáním na podložku kladeš body. Esc pero odloží.")
        } else {
            t!("Klikni na první bod a vznikne uzavřený tvar. Typ jde měnit pro každý úsek. Enter, Esc nebo dvojklik ukončí čáru, Backspace vrátí bod. Shift drží směr po 45°, Ctrl přichytává k mřížce.")
        };
        ui.weak(napoveda);
        ui.checkbox(&mut self.pero.k_objektum, t!("Přichytávat k rohům a hranám objektů"));
        ui.separator();
    }

    /// Jediný vybraný objekt z pera, u kterého se posouvají body.
    pub fn upravovana_cara(&self) -> Option<&Objekt> {
        let mut v = self.projekt.objekty.iter().filter(|o| self.vybrane.contains(&o.id));
        let (Some(o), None) = (v.next(), v.next()) else { return None };
        (self.uprav_body && !self.pero.zapnute && matches!(o.zdroj, Some(Zdroj::Lomena(_)))).then_some(o)
    }

    /// Bod upravované čáry pod myší.
    pub fn bod_cary(&self, m: Pos2, p: &Pohled) -> Option<(u64, usize)> {
        let o = self.upravovana_cara()?;
        let b = o.body_cary();
        let i = (0..b.len()).min_by(|&i, &j| p.na(b[i]).distance(m).total_cmp(&p.na(b[j]).distance(m)))?;
        (p.na(b[i]).distance(m) < 9.0).then_some((o.id, i))
    }

    pub fn posun_bod(&mut self, ui: &egui::Ui, id: u64, i: usize, ted: Bod, p: &Pohled) {
        let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        let Some(o) = self.projekt.objekty.iter().find(|o| o.id == id) else { return };
        let Some(Zdroj::Lomena(l)) = &o.zdroj else { return };
        let (b, n, uzavrena) = (o.body_cary(), l.body.len(), l.uzavrena);
        // Konec tažený na druhý konec čáru uzavře.
        let druhy = match i {
            0 => Some(n - 1),
            i if i == n - 1 => Some(0),
            _ => None,
        };
        let druhy = druhy.filter(|_| !uzavrena && n >= 4).map(|j| b[j]).filter(|d| d.vzdalenost(ted) < p.mm(10.0));
        let soused = b[if i > 0 { i - 1 } else { 1 }];
        let klavesy = s_klavesami(Some(soused), ted, shift, ctrl, self.nastaveni.roztece());
        let k_objektum = self.pero.k_objektum;
        let cil = druhy.or(klavesy).or_else(|| self.prichyt(ted, p.mm(6.0), Some(id)).filter(|_| k_objektum)).unwrap_or(ted);
        if let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == id) {
            o.presun_bod(i, cil);
        }
    }

    /// Dvojklik na bod ho smaže, dvojklik na čáru přidá nový.
    pub fn dvojklik_cary(&mut self, m: Pos2, p: &Pohled) {
        let na_bodu = self.bod_cary(m, p);
        let Some(id) = self.upravovana_cara().map(|o| o.id) else { return };
        let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == id) else { return };
        match na_bodu {
            Some((_, i)) => o.smaz_bod(i),
            None => o.pridej_bod(p.z(m), p.mm(7.0)),
        }
    }

    pub fn kresli_body(&self, k: &egui::Painter, p: &Pohled) {
        if let Some(o) = self.upravovana_cara() {
            for b in o.body_cary() {
                bodik(k, p.na(b), false);
            }
        }
    }

    pub fn uprav_caru(ui: &mut Ui, l: &mut Lomena, uprav_body: &mut bool) {
        ui.checkbox(uprav_body, t!("Posouvat body")).on_hover_text(t!("Vypni, když chceš tvar zvětšit za roh nebo otočit myší"));
        ui.add_enabled(l.body.len() >= 3, egui::Checkbox::new(&mut l.uzavrena, t!("Uzavřený tvar")));
        if *uprav_body {
            ui.weak(t!("Bod přetáhni myší. Dvojklik na čáru bod přidá, dvojklik na bod ho smaže."));
        }
    }
}

fn bodik(k: &egui::Painter, b: Pos2, prvni: bool) {
    let r = Rect::from_center_size(b, vec2(8.0, 8.0));
    let vypln = if prvni { VYBER } else { Color32::WHITE };
    k.rect(r, 1.0, vypln, Stroke::new(1.5, VYBER), egui::StrokeKind::Middle);
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn shift_a_ctrl() {
        let (od, b) = (bod(12.0, 13.0), bod(47.0, 16.0));
        let s = |od, shift, ctrl| s_klavesami(od, b, shift, ctrl, [10.0, 10.0]);
        assert_eq!(s(Some(od), false, false), None);
        assert_eq!(s(Some(od), false, true), Some(bod(50.0, 20.0)));
        assert_eq!(s(None, true, true), Some(bod(50.0, 20.0)));
        let blizko = |a: Option<Bod>, b: Bod| a.unwrap().vzdalenost(b) < 1e-9;
        assert!(blizko(s(Some(od), true, false), bod(47.0, 13.0)));
        assert!(blizko(s(Some(od), true, true), bod(50.0, 13.0)));
        // Vedlejší čáry, a když hlavní nejsou jejich násobkem, chytá se k oběma.
        assert_eq!(na_mrizku(bod(12.4, 17.6), [10.0, 1.0]), bod(12.0, 18.0));
        assert_eq!(na_mrizku(bod(10.4, 8.7), [10.0, 3.0]), bod(10.0, 9.0));
        // Svisle a šikmo.
        assert!(blizko(s_klavesami(Some(od), bod(13.0, 44.0), true, true, [10.0, 10.0]), bod(12.0, 40.0)));
        assert!(blizko(s_klavesami(Some(od), bod(40.0, 42.0), true, true, [10.0, 10.0]), bod(40.0, 41.0)));
    }
}
