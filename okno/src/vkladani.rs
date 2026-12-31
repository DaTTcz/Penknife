//! Vkládání tvarů, textu a obrázků a jejich nastavení v pravém panelu.

use std::path::Path;
use std::sync::OnceLock;

use eframe::egui::{self, ComboBox, DragValue, Slider, TextEdit, Ui};
use jadro::PODLOZKA_MM;
use jadro::geometrie::{Mez, Transformace, Tvar, bod};
use jadro::jazyk::preloz;
use jadro::obrazek::{Obrazek, Podle};
use jadro::operace::Operace;
use jadro::projekt::{Objekt, Zdroj};
use jadro::skupina::Jak;
use jadro::text::{self, Text, Zarovnani};
use jadro::tvary::{self, Druh, MEZ_STRAN, MEZ_VNITRNI, NABIDKA};

use crate::{Okno, spirograf};

fn mm(v: &mut f64, mez: std::ops::RangeInclusive<f64>) -> DragValue<'_> {
    DragValue::new(v).speed(0.1).range(mez).max_decimals(2).suffix(" mm").update_while_editing(false)
}

const SPOJENI: [(&str, Jak, &str); 3] = [
    (klic!("Sjednotit"), Jak::Sjednotit, klic!("Překryté objekty se vyříznou jedním společným obrysem")),
    (klic!("Odečíst"), Jak::Odecist, klic!("Od největšího objektu se odečtou ostatní")),
    (klic!("Průnik"), Jak::Prunik, klic!("Zůstane jen místo, kde se objekty překrývají")),
];

pub type Obrysy = Vec<(Vec<egui::Vec2>, bool)>;

const NAHLED: f32 = 40.0;

/// Zmenší tvary do tlačítka, souřadnice jsou od jeho středu.
pub fn obrysy(tvary: Vec<Tvar>) -> Obrysy {
    obrysy_do(tvary, NAHLED * 0.7)
}

pub fn obrysy_do(tvary: Vec<Tvar>, strana: f32) -> Obrysy {
    let Some(m) = Mez::z(tvary.iter().flat_map(|t| t.body.iter().copied())) else { return vec![] };
    let (s, k) = (m.stred(), strana as f64 / m.sirka().max(m.vyska()).max(1e-6));
    let zmensi = |t: &Tvar| {
        let mut body: Vec<egui::Vec2> = Vec::new();
        for b in &t.body {
            let b = egui::vec2(((b.x - s.x) * k) as f32, ((b.y - s.y) * k) as f32);
            // Podrobná kresba má i desetitisíce bodů, v náhledu nejsou vidět.
            if body.last().is_none_or(|p| (*p - b).length() > 0.3) {
                body.push(b);
            }
        }
        (body, t.uzavreny)
    };
    tvary.iter().map(zmensi).filter(|t| t.0.len() > 1).collect()
}

fn nahledy() -> &'static [Obrysy] {
    static N: OnceLock<Vec<Obrysy>> = OnceLock::new();
    N.get_or_init(|| {
        let nic = Transformace::posun(bod(0.0, 0.0));
        let nahled = |&(_, druh, pomer): &(&str, Druh, f64)| {
            let (w, h) = tvary::velikost(druh, pomer);
            obrysy(druh.cesta(w, h).tvary(&nic))
        };
        NABIDKA.iter().map(nahled).collect()
    })
}

pub fn nahled(ui: &mut Ui, obrysy: &Obrysy) -> egui::Response {
    nahled_tenky(ui, obrysy, 1.5)
}

pub fn nahled_tenky(ui: &mut Ui, obrysy: &Obrysy, cara: f32) -> egui::Response {
    let (r, odezva) = ui.allocate_exact_size(egui::Vec2::splat(NAHLED), egui::Sense::click());
    let v = ui.style().interact(&odezva);
    ui.painter().rect_filled(r, 4.0, v.weak_bg_fill);
    for (o, uzavreny) in obrysy {
        let body = o.iter().map(|b| r.center() + *b).collect();
        let s = egui::Stroke::new(cara, v.fg_stroke.color);
        ui.painter().add(if *uzavreny { egui::Shape::closed_line(body, s) } else { egui::Shape::line(body, s) });
    }
    odezva
}

impl Okno {
    pub fn nabidka_tvaru(&mut self, ui: &mut Ui) {
        egui::Grid::new("tvary").spacing([4.0, 4.0]).show(ui, |ui| {
            for (i, ((nazev, druh, pomer), obrys)) in NABIDKA.iter().zip(nahledy()).enumerate() {
                if nahled(ui, obrys).on_hover_text(preloz(nazev)).clicked() {
                    let (sirka, vyska) = tvary::velikost(*druh, *pomer);
                    // Samotná čára bývá ohyb.
                    let operace = if *druh == Druh::Cara { Operace::Ryha } else { Operace::Rez };
                    self.vloz(Objekt::ze_zdroje(nazev, Zdroj::Tvar { druh: *druh, sirka, vyska }, operace));
                    ui.close();
                }
                if i % 10 == 9 {
                    ui.end_row();
                }
            }
        });
        self.nabidka_moje_tvary(ui);
    }

    pub fn vloz_text(&mut self) {
        self.vloz(Objekt::ze_zdroje("Text", Zdroj::Text(Text::default()), Operace::Rez));
    }

    pub fn vloz(&mut self, mut o: Objekt) {
        self.vypni_pero();
        self.nahled = false;
        self.projekt.na_volne_misto(&mut o);
        let id = self.projekt.pridej(o);
        self.vybrane = [id].into();
    }

    pub fn vloz_obrazek(&mut self, jmeno: &str, cesta: &Path) {
        let data = std::fs::read(cesta).map_err(|e| e.to_string());
        match data.and_then(|d| Obrazek::nacti(&d)) {
            Err(e) => self.chyba(format!("{jmeno}: {e}")),
            Ok(z) => {
                let mut o = Objekt::ze_zdroje(jmeno, Zdroj::Obrazek(z), Operace::Rez);
                if o.cary.is_empty() {
                    // Bez obrysu ho není kam umístit, uživatel nejdřív změní nastavení.
                    o.stred = bod(PODLOZKA_MM / 4.0, PODLOZKA_MM / 4.0);
                    self.chyba(t!("{0}: nic k vyříznutí. Vpravo změň, podle čeho se obrys hledá, nebo citlivost.", jmeno));
                }
                let prazdny = o.cary.is_empty();
                self.vloz_nebo_nech(o, prazdny);
            }
        }
    }

    fn vloz_nebo_nech(&mut self, o: Objekt, na_miste: bool) {
        if na_miste {
            let id = self.projekt.pridej(o);
            self.vybrane = [id].into();
        } else {
            self.vloz(o);
        }
    }

    /// Po puštění myši převede měřítko na rozměry a uklidí prázdné texty.
    pub fn srovnej_objekty(&mut self) {
        if self.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.projekt.objekty.iter_mut().for_each(Objekt::srovnej);
        let Okno { projekt, vybrane, .. } = self;
        projekt.objekty.retain(|o| !o.cary.is_empty() || vybrane.contains(&o.id));
    }

    /// Nastavení jediného vybraného tvaru, textu nebo obrázku.
    pub fn cast_zdroj(&mut self, ui: &mut Ui) {
        let mut vybrane = self.projekt.objekty.iter().filter(|o| self.vybrane.contains(&o.id));
        let (Some(o), None) = (vybrane.next(), vybrane.next()) else { return };
        let (id, Some(puvodni)) = (o.id, o.zdroj.clone()) else { return };
        let mut zdroj = puvodni.clone();
        let rezany = o.operace == Some(Operace::Rez);
        let mut rozdelit = false;
        ui.add_space(4.0);
        ui.push_id(id, |ui| match &mut zdroj {
            Zdroj::Tvar { druh, sirka, vyska } => {
                uprav_tvar(ui, druh, *sirka, vyska);
                if rezany && matches!(druh, Druh::Spirograf(_)) {
                    spirograf::varovani(ui);
                }
            }
            Zdroj::Text(t) => uprav_text(ui, t, &mut self.hledane_pismo),
            Zdroj::Obrazek(z) => uprav_obrazek(ui, z),
            Zdroj::Lomena(l) => Okno::uprav_caru(ui, l, &mut self.uprav_body),
            Zdroj::Skupina(s) => {
                ui.horizontal(|ui| {
                    for (popis, jak, napoveda) in SPOJENI {
                        ui.selectable_value(&mut s.jak, jak, popis).on_hover_text(napoveda);
                    }
                });
                rozdelit = ui.button(t!("Rozdělit na původní objekty")).clicked();
            }
        });
        if rozdelit {
            self.vybrane = self.projekt.rozdel(id).into_iter().collect();
            return;
        }
        if zdroj != puvodni
            && let Some(o) = self.projekt.objekty.iter_mut().find(|o| o.id == id)
        {
            let skupina = matches!(zdroj, Zdroj::Skupina(_));
            let pred = o.clone();
            o.uprav(zdroj);
            if skupina && o.cary.is_empty() {
                *o = pred;
                self.chyba(t!("Takhle by z objektů nic nezbylo."));
            }
        }
    }

    /// Společný obrys z více vybraných objektů.
    pub fn cast_spojeni(&mut self, ui: &mut Ui) {
        if self.vybrane.len() < 2 {
            return;
        }
        ui.add_space(4.0);
        ui.label(t!("Společný obrys"));
        ui.horizontal(|ui| {
            for (popis, jak, napoveda) in SPOJENI {
                if ui.button(preloz(popis)).on_hover_text(preloz(napoveda)).clicked() {
                    match self.projekt.spoj(|id| self.vybrane.contains(&id), jak) {
                        Ok(id) => self.vybrane = [id].into(),
                        Err(e) => self.chyba(e),
                    }
                }
            }
        });
    }
}

fn uprav_tvar(ui: &mut Ui, druh: &mut Druh, sirka: f64, vyska: &mut f64) {
    let pred = *druh;
    if let Druh::Spirograf(s) = druh {
        spirograf::nastaveni(ui, s);
    }
    ui.horizontal(|ui| match druh {
        Druh::Obdelnik { zaobleni } => {
            ui.label(t!("Zaoblení rohů"));
            ui.add(mm(zaobleni, 0.0..=sirka.min(*vyska) / 2.0));
        }
        Druh::Mnohouhelnik { stran } => {
            ui.label(t!("Počet stran"));
            ui.add(DragValue::new(stran).range(MEZ_STRAN).speed(0.1));
        }
        Druh::Hvezda { cipu, vnitrni } => {
            ui.label(t!("Cípů"));
            ui.add(DragValue::new(cipu).range(MEZ_STRAN).speed(0.1));
            ui.label(t!("hloubka"));
            let mut procent = (1.0 - *vnitrni) * 100.0;
            let mez = (1.0 - MEZ_VNITRNI.end()) * 100.0..=(1.0 - MEZ_VNITRNI.start()) * 100.0;
            if ui.add(DragValue::new(&mut procent).range(mez).speed(0.5).max_decimals(0).suffix(" %")).changed() {
                *vnitrni = 1.0 - procent / 100.0;
            }
        }
        Druh::Stitek { roh } => {
            ui.label(t!("Rohy"));
            ui.add(mm(roh, 0.0..=sirka.min(*vyska) * 0.47));
        }
        Druh::Kvet { listku: n } | Druh::Vroubky { pocet: n, .. } | Druh::Kolo { zubu: n } => {
            ui.label(t!("Počet"));
            ui.add(DragValue::new(n).range(MEZ_STRAN).speed(0.1));
        }
        Druh::Elipsa | Druh::Vzor(_) | Druh::Cara | Druh::Spirograf(_) => {}
    });
    // Pravidelný tvar zůstane pravidelný, roztažený se nechá být.
    if let (true, Some(a), Some(b)) = (pred != *druh, pred.pomer(), druh.pomer())
        && (*vyska / sirka / a - 1.0).abs() < 1e-3
    {
        *vyska = sirka * b;
    }
}

fn uprav_text(ui: &mut Ui, t: &mut Text, hledane: &mut String) {
    ui.add(TextEdit::multiline(&mut t.text).desired_rows(2).desired_width(f32::INFINITY).hint_text(t!("Napiš text")));
    let pisma = text::pisma();
    let vyber = ComboBox::from_id_salt("pismo").width(260.0).height(320.0).selected_text(&t.pismo);
    vyber.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        ui.add(TextEdit::singleline(hledane).hint_text(t!("Hledat písmo")));
        let hledej = hledane.to_lowercase();
        for p in pisma.iter().filter(|p| p.to_lowercase().contains(&hledej)) {
            if ui.selectable_label(*p == t.pismo, p).clicked() {
                t.pismo = p.clone();
                ui.close();
            }
        }
    });
    if !pisma.contains(&t.pismo) {
        ui.colored_label(ui.visuals().warn_fg_color, t!("Tohle písmo v počítači není. Po úpravě textu se použije náhradní."));
    }
    ui.horizontal(|ui| {
        ui.label(t!("Velikost"));
        ui.add(mm(&mut t.velikost, 1.0..=300.0)).on_hover_text(t!("Velikost písma. Skutečný rozměr textu ukazuje šířka a výška."));
        ui.toggle_value(&mut t.tucne, t!("Tučné"));
        ui.toggle_value(&mut t.kurziva, t!("Kurzíva"));
    });
    ui.horizontal(|ui| {
        ui.label(t!("Mezery"));
        ui.add(mm(&mut t.mezery, -20.0..=50.0)).on_hover_text(t!("Přidaná mezera mezi znaky"));
        ui.label(t!("Řádky"));
        ui.add(DragValue::new(&mut t.radkovani).range(0.5..=4.0).speed(0.01).max_decimals(2));
    });
    ui.horizontal(|ui| {
        ui.selectable_value(&mut t.zarovnani, Zarovnani::Vlevo, t!("Vlevo"));
        ui.selectable_value(&mut t.zarovnani, Zarovnani::Stred, t!("Na střed"));
        ui.selectable_value(&mut t.zarovnani, Zarovnani::Vpravo, t!("Vpravo"));
    });
    ui.checkbox(&mut t.spojit, t!("Spojit překryté znaky")).on_hover_text(t!("U psacího písma, aby se neřezalo skrz písmena"));
}

fn uprav_obrazek(ui: &mut Ui, z: &mut Obrazek) {
    ui.label(t!("Řezat kolem části, která je"));
    ui.horizontal(|ui| {
        ui.selectable_value(&mut z.podle, Podle::Tmave, t!("tmavá"));
        ui.selectable_value(&mut z.podle, Podle::Svetle, t!("světlá"));
        ui.selectable_value(&mut z.podle, Podle::Pruhlednost, t!("neprůhledná"));
    });
    egui::Grid::new("obrazek").num_columns(2).show(ui, |ui| {
        ui.label(t!("Citlivost"));
        ui.add(Slider::new(&mut z.citlivost, 1..=254)).on_hover_text(t!("Víc znamená větší plochu"));
        ui.end_row();
        ui.label(t!("Vyhlazení"));
        ui.add(Slider::new(&mut z.vyhlazeni, 0..=10));
        ui.end_row();
        ui.label(t!("Odstup řezu"));
        ui.add(mm(&mut z.odstup, -20.0..=50.0)).on_hover_text(t!("Okraj kolem objektu, třeba u samolepek. Záporný řeže uvnitř."));
        ui.end_row();
        ui.label(t!("Vynechat menší než"));
        ui.add(mm(&mut z.nejmensi, 0.0..=50.0));
        ui.end_row();
    });
    ui.checkbox(&mut z.otvory, t!("Řezat i vnitřní obrysy"));
}
