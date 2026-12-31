//! Podložka: kreslení a práce myší.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Shape, Stroke, vec2};
use jadro::PODLOZKA_MM;
use jadro::geometrie::{Bod, Mez, Tvar, bod};
use jadro::operace::{Barva, Operace};
use jadro::obrazek::Obrazek;
use jadro::projekt::{Objekt, Zdroj};

use crate::Okno;
use crate::pero::na_mrizku;

pub fn barva_operace(o: Option<Operace>) -> Color32 {
    match o {
        Some(Operace::Rez) => Color32::from_rgb(0xd4, 0x1c, 0x1c),
        Some(Operace::Ryha) => Color32::from_rgb(0x1f, 0x4f, 0xd8),
        Some(Operace::Tuzka) => Color32::from_rgb(0x12, 0x8a, 0x3a),
        Some(Operace::Nic) => Color32::from_gray(190),
        None => Color32::from_rgb(0xe0, 0x8a, 0x00),
    }
}

/// Totéž pro text v panelech, čitelné i na tmavém pozadí.
pub fn barva_textu(o: Operace, tmavy: bool) -> Color32 {
    match (tmavy, o) {
        (true, Operace::Rez) => Color32::from_rgb(0xff, 0x7b, 0x72),
        (true, Operace::Ryha) => Color32::from_rgb(0x79, 0xa8, 0xff),
        (true, Operace::Tuzka) => Color32::from_rgb(0x5f, 0xd0, 0x80),
        (false, Operace::Nic) => Color32::from_gray(110),
        _ => barva_operace(Some(o)),
    }
}

pub const VYBER: Color32 = Color32::from_rgb(0x00, 0x96, 0xa8);
/// Úchop otáčení je tolik bodů nad objektem.
const NAD: f32 = 26.0;
const PRAVITKO: f32 = 22.0;

enum Tah {
    /// `roh` je levý horní roh výběru, ten se přichytává k mřížce.
    Posun { od: Bod, roh: Bod, puvodni: Vec<(u64, Bod)> },
    Ramecek { od: Bod, pridat: bool },
    /// Protější roh stojí, `roh` je znaménko taženého rohu.
    Velikost { id: u64, pevny: Bod, roh: (f64, f64), meritko: (f64, f64) },
    Otoceni { id: u64, uchop: f64 },
    /// Bod čáry nakreslené perem.
    Vrchol { id: u64, i: usize },
}

pub struct Obrys {
    klic: (Bod, (f64, f64), f64, (bool, bool), usize),
    /// Totéž rozdělené podle operace jednotlivých čar.
    casti: Vec<(Option<Operace>, Option<Barva>, Tvar)>,
    vzor: Objekt,
    pub tvary: Vec<(Option<Barva>, Tvar)>,
    pub mez: Mez,
}

#[derive(Default)]
pub struct Platno {
    /// Bodů obrazovky na mm. Nula: ukázat celou podložku.
    zvetseni: f32,
    stred: Option<Bod>,
    tah: Option<Tah>,
    obrysy: HashMap<u64, Obrys>,
    /// Obrázky vybraných objektů na grafické kartě.
    obrazky: HashMap<u64, (usize, egui::TextureHandle)>,
    pub mys: Option<Bod>,
}

impl Platno {
    pub fn cela(&mut self) {
        self.zvetseni = 0.0;
        self.stred = None;
    }

    /// Bledá předloha pod obrysem, aby bylo vidět, co se podle ní řeže.
    fn kresli_obrazek(&mut self, k: &egui::Painter, p: &Pohled, o: &Objekt, z: &Obrazek) {
        let klic = Arc::as_ptr(&z.data) as usize;
        if self.obrazky.get(&o.id).is_none_or(|t| t.0 != klic) {
            let nejvic = k.ctx().input(|i| i.max_texture_side).min(1024) as u32;
            let b = z.data.zmenseny(nejvic);
            let obraz = egui::ColorImage::from_rgba_unmultiplied([b.width() as usize, b.height() as usize], &b);
            self.obrazky.insert(o.id, (klic, k.ctx().load_texture("obrazek", obraz, egui::TextureOptions::LINEAR)));
        }
        let (Some((_, t)), (w, h), s) = (self.obrazky.get(&o.id), z.rozmer(), o.stred_zdroje) else { return };
        let mut m = egui::Mesh::with_texture(t.id());
        let na_podlozku = o.transformace();
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let misto = na_podlozku.na(bod(u * w - s.x, v * h - s.y));
            let uv = Pos2::new(u as f32, v as f32);
            m.vertices.push(egui::epaint::Vertex { pos: p.na(misto), uv, color: Color32::from_white_alpha(90) });
        }
        m.indices = vec![0, 1, 2, 0, 2, 3];
        k.add(m);
    }

    pub fn obrys(&mut self, o: &Objekt) -> &Obrys {
        let klic = (o.stred, o.meritko, o.uhel, o.zrcadlo, Arc::as_ptr(&o.cary) as usize);
        let e = self.obrysy.entry(o.id);
        let vypocti = || {
            let tvary = o.tvary();
            let mez = Mez::z(tvary.iter().flat_map(|t| t.1.body.iter().copied()))
                .unwrap_or(Mez { od: o.stred, kam: o.stred });
            Obrys { klic, tvary, mez, casti: o.tvary_casti(), vzor: o.clone() }
        };
        let v = e.or_insert_with(vypocti);
        if v.klic != klic || !v.vzor.stejne_operace(o) {
            *v = vypocti();
        }
        v
    }
}

#[derive(Clone, Copy)]
pub struct Pohled {
    pub plocha: Rect,
    zvetseni: f32,
    stred: Bod,
}

impl Pohled {
    /// Kolik mm je tolik bodů obrazovky.
    pub fn mm(&self, bodu: f64) -> f64 {
        bodu / self.zvetseni as f64
    }
    pub fn na(&self, b: Bod) -> Pos2 {
        let c = self.plocha.center();
        Pos2::new(
            c.x + ((b.x - self.stred.x) * self.zvetseni as f64) as f32,
            c.y + ((b.y - self.stred.y) * self.zvetseni as f64) as f32,
        )
    }
    pub fn z(&self, p: Pos2) -> Bod {
        let d = (p - self.plocha.center()) / self.zvetseni;
        bod(self.stred.x + d.x as f64, self.stred.y + d.y as f64)
    }
}

/// Místo na hraně, úchop a úhel úchopu vůči objektu. Úchop je nad horní hranou,
/// u kraje plochy pod dolní.
fn uchop_otoceni(o: &Objekt, p: &Pohled) -> (Pos2, Pos2, f64) {
    let r = o.rohy();
    let u = o.uhel.to_radians() as f32;
    let ven = vec2(u.sin(), -u.cos()) * NAD;
    let (nahore, dole) = (p.na(r[0].mezi(r[1], 0.5)), p.na(r[2].mezi(r[3], 0.5)));
    if p.plocha.shrink(6.0).contains(nahore + ven) || !p.plocha.shrink(6.0).contains(dole - ven) {
        (nahore, nahore + ven, 90.0)
    } else {
        (dole, dole - ven, -90.0)
    }
}

pub fn nejblizsi_na_care(p: Bod, t: &Tvar) -> Option<Bod> {
    let o = t.obrys();
    let mista = o.windows(2).map(|u| p.na_usecce(u[0], u[1]));
    mista.min_by(|a, b| a.vzdalenost(p).total_cmp(&b.vzdalenost(p)))
}

/// Číslo nejbližší čáry objektu.
fn cara_pod(o: &Objekt, p: Bod, blizko: f64) -> Option<usize> {
    let cary = o.jednotlive_cary();
    let mista = cary.iter().filter_map(|c| Some((c.0, nejblizsi_na_care(p, &c.2)?.vzdalenost(p))));
    mista.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|m| m.1 <= blizko).map(|m| m.0)
}

fn u_cary(p: Bod, t: &Tvar, blizko: f64) -> bool {
    nejblizsi_na_care(p, t).is_some_and(|b| b.vzdalenost(p) <= blizko)
}

impl Okno {
    /// Čáry označené uvnitř jediného vybraného objektu.
    pub fn oznacene_cary(&self) -> Option<(&Objekt, &BTreeSet<usize>)> {
        let (id, cary) = &self.cary;
        let jen_on = self.vybrane.len() == 1 && self.vybrane.contains(id) && !cary.is_empty();
        self.projekt.objekty.iter().find(|o| jen_on && o.id == *id).map(|o| (o, cary))
    }

    fn pod_mysi(&mut self, p: Bod, blizko: f64) -> Option<u64> {
        let Okno { projekt, platno, .. } = self;
        projekt.objekty.iter().rev().find_map(|o| {
            let b = platno.obrys(o);
            b.tvary.iter().any(|(_, t)| u_cary(p, t, blizko) || t.uzavreny && t.obsahuje(p)).then_some(o.id)
        })
    }

    pub fn kresli_platno(&mut self, ui: &mut egui::Ui) {
        let cela = ui.available_rect_before_wrap();
        let odezva = ui.allocate_rect(cela, Sense::click_and_drag());
        let plocha = Rect::from_min_max(cela.min + vec2(PRAVITKO, PRAVITKO), cela.max);
        let vejde = (plocha.width().min(plocha.height()) - 24.0).max(50.0) / PODLOZKA_MM as f32;
        if self.platno.zvetseni == 0.0 {
            self.platno.stred = None;
        }
        let mut p = Pohled {
            plocha,
            zvetseni: if self.platno.zvetseni == 0.0 { vejde } else { self.platno.zvetseni },
            stred: self.platno.stred.unwrap_or(bod(PODLOZKA_MM / 2.0, PODLOZKA_MM / 2.0)),
        };

        // Kolečko přibližuje k místu pod myší, prostřední nebo pravé tlačítko posouvá.
        if let Some(m) = odezva.hover_pos() {
            let (kolecko, stipnuti) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let k = (kolecko / 250.0).exp() * stipnuti;
            if k != 1.0 {
                let pred = p.z(m);
                p.zvetseni = (p.zvetseni * k).clamp(vejde * 0.5, 80.0);
                let po = p.z(m);
                p.stred = bod(p.stred.x + pred.x - po.x, p.stred.y + pred.y - po.y);
                (self.platno.zvetseni, self.platno.stred) = (p.zvetseni, Some(p.stred));
            }
        }
        if odezva.dragged_by(PointerButton::Middle) || odezva.dragged_by(PointerButton::Secondary) {
            let d = odezva.drag_delta() / p.zvetseni;
            p.stred = bod(p.stred.x - d.x as f64, p.stred.y - d.y as f64);
            (self.platno.zvetseni, self.platno.stred) = (p.zvetseni, Some(p.stred));
        }
        self.platno.mys = odezva.hover_pos().map(|m| p.z(m));

        if self.pero.zapnute && !self.nahled {
            self.platno.tah = None;
            self.mys_pera(ui, &odezva, &p);
        } else if !self.nahled {
            self.mys(ui, &odezva, &p);
        }
        let k = ui.painter().with_clip_rect(cela);
        // Ve světlém vzhledu šedá, aby byla světlá podložka vidět.
        let okoli = if ui.visuals().dark_mode { ui.visuals().extreme_bg_color } else { Color32::from_gray(0xdc) };
        k.rect_filled(cela, 0.0, okoli);
        let k = ui.painter().with_clip_rect(plocha);
        kresli_podlozku(&k, &p, self.nastaveni.roztece());
        if self.nahled {
            self.kresli_nahled(&k, &p);
        } else {
            self.kresli_objekty(&k, &p, ui, odezva.hover_pos());
            self.kresli_body(&k, &p);
            if self.pero.zapnute {
                self.kresli_pero(&k, &p, ui, odezva.hover_pos());
            }
        }
        kresli_pravitka(ui, cela, &p);
    }

    fn mys(&mut self, ui: &egui::Ui, odezva: &egui::Response, p: &Pohled) {
        let (shift, cmd) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        let pridat = shift || cmd;
        let blizko = 5.0 / p.zvetseni as f64;
        let jediny = match self.vybrane.len() {
            1 => self.projekt.objekty.iter().find(|o| self.vybrane.contains(&o.id)).cloned(),
            _ => None,
        };
        let body = self.upravovana_cara().is_some();
        // Úchop pod daným místem: roh 0 až 3, nebo 4 pro otáčení.
        let uchop = |m: Pos2| {
            // Prázdný text nemá co chytit.
            let o = jediny.as_ref().filter(|o| !o.cary.is_empty() && !body)?;
            if uchop_otoceni(o, p).1.distance(m) < 9.0 {
                return Some(4);
            }
            (0..4).find(|&i| p.na(o.rohy()[i]).distance(m) < 8.0)
        };
        if let Some(m) = odezva.hover_pos().filter(|_| self.platno.tah.is_none()) {
            match uchop(m) {
                None if self.bod_cary(m, p).is_some() => ui.set_cursor_icon(CursorIcon::Grab),
                Some(4) => ui.set_cursor_icon(CursorIcon::Grab),
                Some(0 | 2) => ui.set_cursor_icon(CursorIcon::ResizeNwSe),
                Some(_) => ui.set_cursor_icon(CursorIcon::ResizeNeSw),
                None => {}
            }
        }

        if odezva.drag_started_by(PointerButton::Primary)
            && let Some(m) = ui.input(|i| i.pointer.press_origin())
        {
            let od = p.z(m);
            let vrchol = self.bod_cary(m, p);
            self.platno.tah = Some(match (uchop(m), &jediny) {
                _ if vrchol.is_some() => vrchol.map(|(id, i)| Tah::Vrchol { id, i }).unwrap(),
                (Some(4), Some(o)) => Tah::Otoceni { id: o.id, uchop: uchop_otoceni(o, p).2 },
                (Some(i), Some(o)) => {
                    let roh = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][i];
                    Tah::Velikost { id: o.id, pevny: o.rohy()[(i + 2) % 4], roh, meritko: o.meritko }
                }
                _ => match self.pod_mysi(od, blizko) {
                    Some(id) => {
                        if !self.vybrane.contains(&id) {
                            // Ctrl při tažení přichytává k mřížce, přidává jen Shift.
                            if !shift {
                                self.vybrane.clear();
                            }
                            self.vybrane.insert(id);
                        }
                        let v = self.projekt.objekty.iter().filter(|o| self.vybrane.contains(&o.id));
                        let mez = v.clone().map(|o| self.platno.obrysy.get(&o.id).map_or_else(|| o.mez(), |b| b.mez)).reduce(Mez::spoj);
                        Tah::Posun { od, roh: mez.map_or(od, |m| m.od), puvodni: v.map(|o| (o.id, o.stred)).collect() }
                    }
                    None => Tah::Ramecek { od, pridat },
                },
            });
        }
        if odezva.double_clicked_by(PointerButton::Primary)
            && let Some(m) = odezva.interact_pointer_pos()
        {
            self.dvojklik_cary(m, p);
        } else if odezva.clicked()
            && let Some(m) = odezva.interact_pointer_pos().filter(|m| self.bod_cary(*m, p).is_none())
        {
            let id = self.pod_mysi(p.z(m), blizko);
            // Druhé klepnutí na čáru už vybraného objektu označí jen ji.
            if let Some(o) = jediny.as_ref().filter(|o| Some(o.id) == id)
                && let Some(i) = cara_pod(o, p.z(m), blizko)
            {
                if self.cary.0 != o.id || !pridat {
                    self.cary = (o.id, Default::default());
                }
                if !self.cary.1.insert(i) {
                    self.cary.1.remove(&i);
                }
                return;
            }
            self.cary.1.clear();
            if !pridat {
                self.vybrane.clear();
            }
            if let Some(id) = id
                && !self.vybrane.insert(id)
            {
                self.vybrane.remove(&id);
            }
        }

        let Some(m) = ui.input(|i| i.pointer.interact_pos()) else { return };
        let ted = p.z(m);
        let zamek = self.zamek != shift;
        if let Some(Tah::Vrchol { id, i }) = self.platno.tah {
            self.posun_bod(ui, id, i, ted, p);
            if !ui.input(|i| i.pointer.primary_down()) {
                self.platno.tah = None;
                self.projekt.objekty.iter_mut().filter(|o| o.id == id).for_each(Objekt::uzavri_caru);
            }
            return;
        }
        match &self.platno.tah {
            Some(Tah::Posun { od, roh, puvodni }) => {
                let (mut dx, mut dy) = (ted.x - od.x, ted.y - od.y);
                let vodorovne = dx.abs() >= dy.abs();
                if cmd {
                    let cil = na_mrizku(bod(roh.x + dx, roh.y + dy), self.nastaveni.roztece());
                    (dx, dy) = (cil.x - roh.x, cil.y - roh.y);
                }
                if shift {
                    (dx, dy) = if vodorovne { (dx, 0.0) } else { (0.0, dy) };
                }
                for (id, s) in puvodni {
                    if let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == *id) {
                        o.stred = bod(s.x + dx, s.y + dy);
                    }
                }
            }
            &Some(Tah::Velikost { id, pevny, roh, meritko }) => {
                if let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == id) {
                    let (s, c) = o.uhel.to_radians().sin_cos();
                    let (dx, dy) = (ted.x - pevny.x, ted.y - pevny.y);
                    // Vektor od pevného rohu v osách objektu.
                    let v = ((dx * c + dy * s) * roh.0, (-dx * s + dy * c) * roh.1);
                    let puv = (o.puvodni.0 * meritko.0, o.puvodni.1 * meritko.1);
                    let pomer = |v: f64, puv: f64| if puv > 1e-6 { (v / puv).max(0.1 / puv) } else { 1.0 };
                    let mut k = (pomer(v.0, puv.0), pomer(v.1, puv.1));
                    if zamek {
                        // Kolmý průmět myši na úhlopříčku.
                        let q = (v.0 * puv.0 + v.1 * puv.1) / (puv.0 * puv.0 + puv.1 * puv.1);
                        let q = q.max(0.1 / puv.0.max(puv.1));
                        k = (q, q);
                    }
                    o.meritko = (meritko.0 * k.0, meritko.1 * k.1);
                    let (w, h) = (puv.0 * k.0 / 2.0 * roh.0, puv.1 * k.1 / 2.0 * roh.1);
                    o.stred = bod(pevny.x + w * c - h * s, pevny.y + w * s + h * c);
                }
            }
            &Some(Tah::Otoceni { id, uchop }) => {
                if let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == id) {
                    let u = o.stred.smer_k(ted).to_degrees() + uchop;
                    let krok = if shift { 15.0 } else { 1.0 };
                    let u = ((u / krok).round() * krok).rem_euclid(360.0);
                    o.uhel = if u > 180.0 { u - 360.0 } else { u };
                }
            }
            _ => {}
        }
        if !ui.input(|i| i.pointer.primary_down())
            && let Some(Tah::Ramecek { od, pridat }) = self.platno.tah.take() {
                let r = Mez::z([od, ted]).unwrap();
                if !pridat {
                    self.vybrane.clear();
                }
                let Okno { projekt, platno, vybrane, .. } = self;
                vybrane.extend(projekt.objekty.iter().filter(|o| {
                    let m = platno.obrys(o).mez;
                    m.od.x >= r.od.x && m.od.y >= r.od.y && m.kam.x <= r.kam.x && m.kam.y <= r.kam.y
                }).map(|o| o.id));
            }
    }

    fn kresli_objekty(&mut self, k: &egui::Painter, p: &Pohled, ui: &egui::Ui, hover: Option<Pos2>) {
        let oznacene = self.oznacene_cary().map(|(o, c)| (o.clone(), c.clone()));
        let tmavy = ui.visuals().dark_mode;
        let bez_rohu = self.pero.zapnute || self.upravovana_cara().is_some();
        let pod_mysi = hover.filter(|m| !self.pero.zapnute && self.platno.tah.is_none() && self.bod_cary(*m, p).is_none());
        let Okno { projekt, platno, vybrane, .. } = self;
        platno.obrysy.retain(|id, _| projekt.objekty.iter().any(|o| o.id == *id));
        platno.obrazky.retain(|id, _| vybrane.contains(id));
        // Předlohy první, ať nezesvětlí čáry sousedních objektů.
        let podlozka = Rect::from_two_pos(p.na(bod(0.0, 0.0)), p.na(bod(PODLOZKA_MM, PODLOZKA_MM)));
        let kp = k.with_clip_rect(k.clip_rect().intersect(podlozka));
        for o in projekt.objekty.iter().filter(|o| vybrane.contains(&o.id)) {
            if let Some(Zdroj::Obrazek(z)) = &o.zdroj {
                platno.kresli_obrazek(&kp, p, o, z);
            }
        }
        // Rámeček pod čarami, ať u obdélníku nezakryje jejich barvu.
        for o in projekt.objekty.iter().filter(|o| vybrane.contains(&o.id) && !o.cary.is_empty() && !bez_rohu) {
            k.add(Shape::closed_line(o.rohy().map(|b| p.na(b)).to_vec(), Stroke::new(1.0, VYBER)));
        }
        for o in &projekt.objekty {
            let vybrany = vybrane.contains(&o.id);
            let obrys = platno.obrys(o);
            let m = obrys.mez;
            let cele = m.od.x >= 0.0 && m.od.y >= 0.0 && m.kam.x <= PODLOZKA_MM && m.kam.y <= PODLOZKA_MM;
            for (typ, b, t) in &obrys.casti {
                let body: Vec<Pos2> = t.body.iter().map(|&b| p.na(b)).collect();
                let operace = typ.or(projekt.operace(o, *b));
                let cara = |barva| {
                    let s = Stroke::new(if vybrany { 2.0 } else { 1.4 }, barva);
                    if t.uzavreny { Shape::closed_line(body.clone(), s) } else { Shape::line(body.clone(), s) }
                };
                // Podložka je světlá vždycky, tmavé je jen okolí.
                if tmavy && !cele {
                    k.add(cara(operace.map_or(barva_operace(None), |o| barva_textu(o, true))));
                    kp.add(cara(barva_operace(operace)));
                } else {
                    k.add(cara(barva_operace(operace)));
                }
            }
        }
        // Čára, kterou by klepnutí označilo.
        if let Some(m) = pod_mysi
            && let [o] = projekt.objekty.iter().filter(|o| vybrane.contains(&o.id)).collect::<Vec<_>>()[..]
            && let Some(i) = cara_pod(o, p.z(m), 5.0 / p.zvetseni as f64)
        {
            for (_, _, t) in o.jednotlive_cary().iter().filter(|c| c.0 == i) {
                let body = t.obrys().iter().map(|&b| p.na(b)).collect();
                k.add(Shape::line(body, Stroke::new(9.0, VYBER.gamma_multiply(0.35))));
            }
        }
        if let Some((o, cary)) = &oznacene {
            for (i, b, t) in o.jednotlive_cary().into_iter().filter(|c| cary.contains(&c.0)) {
                let body: Vec<Pos2> = t.obrys().iter().map(|&b| p.na(b)).collect();
                let barva = barva_operace(o.operace_cary(i).or(projekt.operace(o, b)));
                k.add(Shape::line(body.clone(), Stroke::new(11.0, VYBER.gamma_multiply(0.7))));
                k.add(Shape::line(body.clone(), Stroke::new(6.0, Color32::WHITE)));
                k.add(Shape::line(body, Stroke::new(3.0, barva)));
            }
        }
        if vybrane.len() == 1 && !bez_rohu {
            for o in projekt.objekty.iter().filter(|o| vybrane.contains(&o.id) && !o.cary.is_empty()) {
                let r = o.rohy().map(|b| p.na(b));
                let (hrana, u, _) = uchop_otoceni(o, p);
                k.line_segment([hrana, u], Stroke::new(1.0, VYBER));
                k.circle(u, 5.0, Color32::WHITE, Stroke::new(1.5, VYBER));
                for r in r {
                    let r = Rect::from_center_size(r, vec2(9.0, 9.0));
                    k.rect(r, 1.0, Color32::WHITE, Stroke::new(1.5, VYBER), egui::StrokeKind::Middle);
                }
            }
        }
        if let (Some(Tah::Ramecek { od, .. }), Some(m)) = (&platno.tah, ui.input(|i| i.pointer.interact_pos())) {
            let r = Rect::from_two_pos(p.na(*od), m);
            k.rect(r, 0.0, VYBER.gamma_multiply(0.12), Stroke::new(1.0, VYBER), egui::StrokeKind::Middle);
        }
        if projekt.objekty.is_empty() && !bez_rohu {
            let s = p.na(bod(PODLOZKA_MM / 2.0, PODLOZKA_MM / 2.0));
            let t = t!("Přetáhni sem SVG nebo obrázek,\nnebo vlevo vlož tvar či text");
            k.text(s, Align2::CENTER_CENTER, t, FontId::proportional(18.0), Color32::from_gray(130));
        }
    }

    fn kresli_nahled(&mut self, k: &egui::Painter, p: &Pohled) {
        let Ok(davky) = &self.davky.1 else {
            let s = p.na(bod(PODLOZKA_MM / 2.0, PODLOZKA_MM / 2.0));
            let t = t!("Dráha se nedá spočítat, důvod je dole.");
            k.text(s, Align2::CENTER_CENTER, t, FontId::proportional(18.0), barva_operace(Some(Operace::Rez)));
            return;
        };
        for d in davky {
            let mut poloha = bod(0.0, 0.0);
            for (i, t) in d.tahy.iter().enumerate() {
                let body: Vec<Pos2> = t.osa.iter().map(|&b| p.na(b)).collect();
                let prejezd = Stroke::new(1.0, Color32::from_gray(160));
                k.extend(Shape::dashed_line(&[p.na(poloha), body[0]], prejezd, 5.0, 4.0));
                let b = barva_operace(Some(t.operace));
                k.circle_filled(body[0], 2.5, b);
                k.text(body[0] + vec2(4.0, -3.0), Align2::LEFT_BOTTOM, i + 1, FontId::proportional(12.0), b);
                poloha = t.osa[t.osa.len() - 1];
                k.add(Shape::line(body, Stroke::new(1.5, b)));
            }
        }
    }
}

fn kresli_podlozku(k: &egui::Painter, p: &Pohled, [hlavni, vedlejsi]: [f64; 2]) {
    let r = Rect::from_two_pos(p.na(bod(0.0, 0.0)), p.na(bod(PODLOZKA_MM, PODLOZKA_MM)));
    k.rect_filled(r, 0.0, Color32::from_rgb(0xfb, 0xfb, 0xf8));
    let cary = |krok: f64, seda: u8| {
        let s = Stroke::new(1.0, Color32::from_gray(seda));
        for i in 0..=(PODLOZKA_MM / krok) as i32 {
            let x = i as f64 * krok;
            k.line_segment([p.na(bod(x, 0.0)), p.na(bod(x, PODLOZKA_MM))], s);
            k.line_segment([p.na(bod(0.0, x)), p.na(bod(PODLOZKA_MM, x))], s);
        }
    };
    // Když by čáry splývaly, vedlejší se skryjí a hlavní prořídnou. Přichytává se pořád ke všem.
    if vedlejsi * p.zvetseni as f64 >= 5.0 {
        cary(vedlejsi, 232);
    }
    let krok = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0].map(|n| n * hlavni).into_iter().find(|k| k * p.zvetseni as f64 >= 6.0);
    cary(krok.unwrap_or(hlavni * 100.0), 200);
    k.rect_stroke(r, 0.0, Stroke::new(1.5, Color32::from_gray(120)), egui::StrokeKind::Outside);
}

/// Pravítka drží u okraje podložky. Když je okraj mimo obraz, zůstanou u kraje okna.
fn kresli_pravitka(ui: &egui::Ui, cela: Rect, p: &Pohled) {
    let k = ui.painter().with_clip_rect(cela);
    let v = ui.visuals();
    let (pozadi, text) = (v.panel_fill, v.text_color());
    let (od, kam) = (p.na(bod(0.0, 0.0)), p.na(bod(PODLOZKA_MM, PODLOZKA_MM)));
    // Vnitřní roh, kde se pravítka potkávají.
    let roh = od.max(p.plocha.min).min(cela.max);
    let vnejsi = roh - vec2(PRAVITKO, PRAVITKO);
    k.rect_filled(Rect::from_min_max(vnejsi, Pos2::new(kam.x.max(roh.x), roh.y)), 0.0, pozadi);
    k.rect_filled(Rect::from_min_max(vnejsi, Pos2::new(roh.x, kam.y.max(roh.y))), 0.0, pozadi);
    // Popisek aspoň každých 45 bodů.
    let krok = [1, 2, 5, 10, 20, 50, 100].into_iter().find(|&s| s as f32 * p.zvetseni >= 45.0).unwrap_or(100);
    let pismo = FontId::proportional(10.0);
    let c = Stroke::new(1.0, text.gamma_multiply(0.6));
    for i in (0..=PODLOZKA_MM as i32).step_by(krok) {
        let b = p.na(bod(i as f64, i as f64));
        if b.x >= roh.x - 0.5 {
            k.line_segment([Pos2::new(b.x, roh.y - 7.0), Pos2::new(b.x, roh.y)], c);
            k.text(Pos2::new(b.x, vnejsi.y + 2.0), Align2::CENTER_TOP, i, pismo.clone(), text);
        }
        if b.y >= roh.y - 0.5 {
            k.line_segment([Pos2::new(roh.x - 5.0, b.y), Pos2::new(roh.x, b.y)], c);
            k.text(Pos2::new(roh.x - 6.0, b.y), Align2::RIGHT_CENTER, i, pismo.clone(), text);
        }
    }
}
