//! Lišta nástrojů, stavový řádek a vlastnosti vpravo.

use std::collections::BTreeMap;

use eframe::egui::{self, Button, ComboBox, DragValue, RichText, Ui};
use jadro::geometrie::Mez;
use jadro::jazyk::{nazev, preloz};
use jadro::operace::{Barva, Operace};
use jadro::projekt::{Objekt, nazev_barvy};
use jadro::uloha::{MEZ_RYCHLOSTI, Material, Nastroj, mez_sily};

use crate::ikony::{self, Ikona};
use crate::nastaveni::MEZ_MRIZKY;
use crate::platno::barva_textu;
use crate::{Okno, PoUlozeni, knihovna, odeslani, skladani};

const ZRCADLENI: [(&str, bool, &str); 2] =
    [(klic!("Vodorovně"), true, klic!("Prohodí levou a pravou stranu (klávesa H)")), (klic!("Svisle"), false, klic!("Prohodí horní a dolní stranu (klávesa V)"))];
const OPERACE: [Operace; 4] = [Operace::Rez, Operace::Ryha, Operace::Tuzka, Operace::Nic];

/// Číslo, které se zapíše až po potvrzení, ne po každé klávese.
fn cislo<'a>(v: &'a mut f64, jednotka: &'a str) -> DragValue<'a> {
    DragValue::new(v).speed(0.5).max_decimals(2).suffix(jednotka).update_while_editing(false)
}

pub fn popis(ui: &Ui, o: Operace) -> RichText {
    RichText::new(o.to_string()).color(barva_textu(o, ui.visuals().dark_mode)).strong()
}

/// Tlačítko se zahnutou šipkou. Písmo programu šipky nemá, proto se kreslí.
fn tlacitko_historie(ui: &mut Ui, jde: bool, popis: &str, zpet: bool) -> egui::Response {
    let b = ui.add_enabled(jde, Button::new(RichText::new(format!("       {popis}")).strong()));
    let barva = if jde { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
    ikony::historie(ui.painter(), egui::pos2(b.rect.left() + 15.0, b.rect.center().y), barva, zpet);
    b
}

impl Okno {
    pub fn panel_nabidky(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(t!("Soubor"), |ui| {
                ui.set_min_width(210.0);
                let polozka = |ui: &mut Ui, popis: &str, klavesy: &str| ui.add(Button::new(popis).shortcut_text(klavesy)).clicked();
                if polozka(ui, t!("Nový"), "Ctrl+N") {
                    self.zeptej_se(PoUlozeni::Novy);
                }
                if polozka(ui, t!("Otevřít…"), "Ctrl+O") {
                    self.zeptej_se(PoUlozeni::Otevrit(None));
                }
                ui.separator();
                if polozka(ui, t!("Uložit"), "Ctrl+S") {
                    self.uloz(false);
                }
                if polozka(ui, t!("Uložit jako…"), "Ctrl+Shift+S") {
                    self.uloz(true);
                }
                ui.separator();
                if polozka(ui, t!("Importovat…"), "Ctrl+I") {
                    self.soubory.import();
                }
                ui.separator();
                if polozka(ui, t!("Konec"), "") {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            if ui.button(t!("Plotr")).on_hover_text(t!("Najít plotr, připojit ho a odpojit")).clicked() {
                self.plotr.otevri_okno(&self.ctx);
            }
            if ui.button(t!("Nastavení")).on_hover_text(t!("Vzhled a jazyk programu")).clicked() {
                self.okno_nastaveni = true;
            }
            ui.menu_button(t!("Nápověda"), |ui| {
                if ui.button(t!("O programu")).clicked() {
                    self.o_programu.otevreno = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.verze_v_menu(ui));
        });
    }

    pub fn panel_nastroju(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let vyber = !self.vybrane.is_empty();
            if tlacitko_historie(ui, self.jde_zpet(), t!("Zpět"), true).on_hover_text("Ctrl+Z").clicked() {
                self.krok_historie(true);
            }
            if tlacitko_historie(ui, !self.znovu.is_empty(), t!("Dopředu"), false).on_hover_text(t!("Ctrl+Y nebo Ctrl+Shift+Z")).clicked() {
                self.krok_historie(false);
            }
            ui.separator();
            if ui.add_enabled(vyber, Button::new(t!("Duplikovat"))).on_hover_text("Ctrl+D").clicked() {
                self.duplikuj();
            }
            if ui.add_enabled(vyber, Button::new(t!("Smazat"))).on_hover_text(t!("Delete. Když je označená čára, smaže jen ji.")).clicked() {
                self.smaz_vybrane();
            }
            ui.separator();
            let je_co = !self.projekt.objekty.is_empty();
            if ui.add_enabled(je_co, Button::new(t!("Uspořádat…"))).on_hover_text(t!("Přeskládá objekty na podložku co nejtěsněji")).clicked() {
                self.skladani = Some(skladani::Dialog::usporadat(self));
            }
            if ui.add_enabled(vyber, Button::new(t!("Vyplnit podložku…"))).on_hover_text(t!("Namnoží vybrané, kolikrát se vejde")).clicked() {
                self.skladani = Some(skladani::Dialog::vyplnit());
            }
            ui.separator();
            if ui.button(t!("Celá podložka")).on_hover_text(t!("Kolečko přibližuje, pravé tlačítko posouvá")).clicked() {
                self.platno.cela();
            }
            ui.toggle_value(&mut self.nahled, t!("Náhled dráhy")).on_hover_text(t!("Kudy a v jakém pořadí nástroj pojede"));
        });
        ui.add_space(4.0);
    }

    /// Sloupec ikon vlevo: co jde na podložku přidat.
    pub fn panel_vkladani(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            let import = ikony::tlacitko(ui, Ikona::Import, false);
            if import.on_hover_text(t!("Import: kresba SVG nebo obrázek PNG a JPG (Ctrl+I). Soubor jde i přetáhnout na podložku.")).clicked() {
                self.soubory.import();
            }
            let tvary = ikony::tlacitko(ui, Ikona::Tvary, false).on_hover_text(t!("Tvary"));
            egui::Popup::menu(&tvary).align(egui::RectAlign::RIGHT_START).show(|ui| self.nabidka_tvaru(ui));
            if ikony::tlacitko(ui, Ikona::Text, false).on_hover_text(t!("Text")).clicked() {
                self.vloz_text();
            }
            if ikony::tlacitko(ui, Ikona::Pero, self.pero.zapnute).on_hover_text(t!("Pero: kreslení čar klikáním (P)")).clicked() {
                self.prepni_pero();
            }
            if ikony::tlacitko(ui, Ikona::Spirograf, false).on_hover_text(t!("Spirograf: obrazce z ozubených koleček")).clicked() {
                self.spirograf = Some(Default::default());
            }
        });
    }

    /// Velká tlačítka pod vlastnostmi, vidět jsou pořád.
    pub fn panel_vystupu(&mut self, ui: &mut Ui) {
        // Rozkreslená čára v úloze ještě není.
        let pripraveno = matches!(&self.davky.1, Ok(d) if !d.is_empty()) && self.pero.body.is_empty();
        let sirka = ui.available_width();
        ui.add_space(8.0);
        self.stav_plotru(ui);
        let p = &self.projekt;
        let podlozka = if p.pocet_podlozek() > 1 { t!("Podložka {0}, materiál", p.aktivni() + 1) } else { t!("Materiál").into() };
        ui.add(egui::Label::new(format!("{podlozka}: {}", nazev(&p.material.nazev))).truncate());
        ui.add_space(4.0);
        let b = Button::new(RichText::new(t!("Uložit HPGL")).size(16.0));
        if ui.add_enabled_ui(pripraveno, |ui| ui.add_sized([sirka, 36.0], b)).inner.clicked() {
            self.uloz_hpgl();
        }
        ui.add_space(2.0);
        let b = Button::new(RichText::new(t!("Odeslat do plotru")).size(18.0).strong().color(egui::Color32::WHITE))
            .fill(egui::Color32::from_rgb(0x00, 0x7f, 0x8f));
        if ui.add_enabled_ui(pripraveno, |ui| ui.add_sized([sirka, 48.0], b)).inner.clicked() {
            self.odeslani = Some(odeslani::Dialog::default());
        }
        ui.add_space(8.0);
    }

    pub fn panel_stavu(&mut self, ui: &mut Ui) {
        let mut zavrit = false;
        for u in &self.upozorneni {
            ui.colored_label(ui.visuals().warn_fg_color, u);
        }
        if !self.upozorneni.is_empty() && ui.small_button(t!("Skrýt upozornění")).clicked() {
            zavrit = true;
        }
        if zavrit {
            self.upozorneni.clear();
        }
        ui.horizontal(|ui| {
            match self.platno.mys {
                Some(m) => ui.monospace(format!("X {:6.1}  Y {:6.1} mm", m.x, m.y)),
                None => ui.monospace("X    –    Y    –   mm"),
            };
            ui.separator();
            ui.label(t!("Mřížka"));
            let n = &mut self.nastaveni;
            let hlavni = n.mrizka;
            let mut hotovo = false;
            for (hodnota, popis, max, napoveda) in [
                (&mut n.mrizka, t!("hlavní "), *MEZ_MRIZKY.end(), t!("Rozteč výraznějších čar mřížky.")),
                (&mut n.mrizka_vedlejsi, t!("vedlejší "), hlavni, t!("Rozteč slabších čar. Při oddálení se skryjí, aby nesplývaly.")),
            ] {
                let pole = DragValue::new(hodnota).range(*MEZ_MRIZKY.start()..=max).speed(0.1).max_decimals(2);
                let b = ui.add(pole.prefix(popis).suffix(" mm").update_while_editing(false));
                let b = b.on_hover_text(t!("{0} S Ctrl se k mřížce přichytává pero, body i posouvané objekty.", napoveda));
                hotovo |= b.drag_stopped() || b.lost_focus();
            }
            if hotovo {
                n.srovnej_mrizku();
                if let Err(e) = n.uloz() {
                    self.chyba(e);
                }
            }
            ui.separator();
            if let Err(e) = &self.davky.1 {
                ui.colored_label(ui.visuals().error_fg_color, velke_pismeno(e));
            } else if let Some((t, chyba)) = &self.zprava {
                let b = if *chyba { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                ui.colored_label(b, t);
            } else {
                ui.label(t!("Objektů: {0}", self.projekt.objekty.len()));
            }
        });
    }

    pub fn panel_vlastnosti(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        if self.pero.zapnute {
            self.cast_pero(ui);
        }
        ui.heading(t!("Objekt"));
        self.cast_objekt(ui);
        self.cast_zdroj(ui);
        self.cast_spojeni(ui);
        self.tlacitko_do_mych_tvaru(ui);
        ui.separator();
        ui.heading(t!("Barvy"));
        self.cast_barvy(ui);
        ui.separator();
        ui.heading(t!("Materiál"));
        self.cast_material(ui);
    }

    fn cast_objekt(&mut self, ui: &mut Ui) {
        let vybrane = self.vybrane.clone();
        let Some(m) = self
            .projekt
            .objekty
            .iter()
            .filter(|o| vybrane.contains(&o.id))
            .map(|o| self.platno.obrys(o).mez)
            .reduce(Mez::spoj)
        else {
            ui.weak(t!("Klikni na objekt na podložce."));
            return;
        };
        let mut jediny: Vec<&mut Objekt> =
            self.projekt.objekty.iter_mut().filter(|o| vybrane.contains(&o.id)).collect();
        match jediny.as_slice() {
            [o] => ui.add(egui::Label::new(nazev(&o.nazev)).truncate()),
            v => ui.label(t!("Vybráno objektů: {0}", v.len())),
        };
        let (mut x, mut y) = (m.od.x, m.od.y);
        egui::Grid::new("objekt").num_columns(4).show(ui, |ui| {
            ui.label("X");
            let zx = ui.add(cislo(&mut x, " mm")).changed();
            ui.label("Y");
            let zy = ui.add(cislo(&mut y, " mm")).changed();
            ui.end_row();
            if zx || zy {
                for o in &mut jediny {
                    o.stred.x += x - m.od.x;
                    o.stred.y += y - m.od.y;
                }
            }
            if let [o] = jediny.as_mut_slice() {
                let (mut w, mut h) = o.velikost();
                ui.label(t!("Šířka"));
                let w_jde = o.puvodni.0 > 1e-6;
                if ui.add_enabled(w_jde, cislo(&mut w, " mm").range(if w_jde { 0.1 } else { 0.0 }..=2000.0)).changed() {
                    o.nastav_velikost(0, w, self.zamek);
                }
                ui.label(t!("Výška"));
                let h_jde = o.puvodni.1 > 1e-6;
                if ui.add_enabled(h_jde, cislo(&mut h, " mm").range(if h_jde { 0.1 } else { 0.0 }..=2000.0)).changed() {
                    o.nastav_velikost(1, h, self.zamek);
                }
                ui.end_row();
                ui.label(t!("Otočení"));
                ui.add(cislo(&mut o.uhel, "°").range(-360.0..=360.0));
                ui.end_row();
            }
        });
        if jediny.len() == 1 {
            ui.checkbox(&mut self.zamek, t!("Zachovat poměr stran")).on_hover_text(t!("Shift při tažení rohu to obrátí"));
        }

        let spolecna = jediny[0].operace;
        let ruzne = jediny.iter().any(|o| o.operace != spolecna || o.ma_ruzne_cary());
        let stejna = !ruzne;
        ui.horizontal(|ui| {
            ui.label(t!("Operace"));
            let text = match spolecna {
                _ if ruzne => RichText::new(t!("různé")),
                None => RichText::new(t!("podle barev")),
                Some(o) => popis(ui, o),
            };
            ComboBox::from_id_salt("operace objektu").selected_text(text).show_ui(ui, |ui| {
                let mut nova = None;
                if ui.selectable_label(stejna && spolecna.is_none(), t!("podle barev")).clicked() {
                    nova = Some(None);
                }
                for o in OPERACE {
                    if ui.selectable_label(stejna && spolecna == Some(o), popis(ui, o)).clicked() {
                        nova = Some(Some(o));
                    }
                }
                if let Some(n) = nova {
                    jediny.iter_mut().for_each(|o| o.nastav_operaci(n));
                }
            });
        });

        self.cast_jednotlive_cary(ui);
        self.cast_rozlozeni(ui);

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(t!("Zrcadlit"));
            for (popis, vodorovne, napoveda) in ZRCADLENI {
                if ui.button(preloz(popis)).on_hover_text(preloz(napoveda)).clicked() {
                    self.projekt.zrcadli(|id| vybrane.contains(&id), vodorovne);
                }
            }
        });
        ui.add_space(4.0);
        let (s, r, m) = &mut self.kopie;
        ui.label(t!("Rozmnožit do sloupců a řad")).on_hover_text(t!("Z výběru udělá víc stejných kusů vedle sebe a pod sebou"));
        ui.horizontal(|ui| {
            ui.add(DragValue::new(s).range(1..=30).prefix(t!("sloupců "))).on_hover_text(t!("Kolik kusů bude vedle sebe, i s původním"));
            ui.add(DragValue::new(r).range(1..=30).prefix(t!("řad "))).on_hover_text(t!("Kolik řad bude pod sebou, i s původní"));
            ui.add(cislo(m, " mm").range(0.0..=100.0).prefix(t!("mezera "))).on_hover_text(t!("Volné místo mezi kusy"));
        });
        let kusu = *s * *r;
        ui.horizontal(|ui| {
            if ui.add_enabled(kusu > 1, Button::new(t!("Rozmnožit"))).clicked() {
                let ids: Vec<u64> = vybrane.iter().copied().collect();
                let (s, r, m) = self.kopie;
                let nove = self.projekt.rozmnoz(&ids, s, r, m);
                self.vybrane.extend(nove);
            }
            ui.weak(t!("celkem {0}× i s původním", kusu));
        });
    }

    /// Rozložení na čáry a spojení zpátky.
    fn cast_rozlozeni(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button(t!("Rozložit na čáry")).on_hover_text(t!("Z každé strany bude samostatná čára, kterou jde posunout nebo smazat")).clicked() {
                let nove = self.projekt.rozloz(|id| self.vybrane.contains(&id));
                if nove.is_empty() {
                    self.zprava = Some((t!("Tohle už je jediná čára.").into(), false));
                } else {
                    // Bez výběru jde hned chytit kterákoli čára.
                    self.cary.1.clear();
                    self.vybrane.clear();
                    self.zprava = Some((t!("Rozloženo, samostatných čar: {0}", nove.len()), false));
                }
            }
            let vic = self.vybrane.len() > 1;
            if vic && ui.button(t!("Spojit čáry")).on_hover_text(t!("Spojí vybrané čáry, které se dotýkají konci")).clicked() {
                let nove = self.projekt.spoj_cary(|id| self.vybrane.contains(&id));
                if nove.is_empty() {
                    self.chyba(t!("Vybrané čáry se konci nedotýkají."));
                } else {
                    self.cary.1.clear();
                    self.vybrane = nove.into_iter().collect();
                    self.zprava = Some((t!("Čáry jsou spojené.").into(), false));
                }
            }
        });
    }

    /// Typ jen pro označené čáry uvnitř objektu.
    fn cast_jednotlive_cary(&mut self, ui: &mut Ui) {
        if self.vybrane.len() != 1 {
            return;
        }
        let Some((o, cary)) = self.oznacene_cary().map(|(o, c)| (o.clone(), c.clone())) else {
            ui.weak(t!("Klikni na čáru a změníš nebo smažeš jen ji."));
            return;
        };
        let barvy: Vec<_> = o.jednotlive_cary().into_iter().filter(|c| cary.contains(&c.0)).map(|c| (c.0, c.1)).collect();
        let ted = |op: Operace| barvy.iter().all(|&(i, b)| o.operace_cary(i).or(self.projekt.operace(&o, b)) == Some(op));
        let mut nova = None;
        ui.horizontal(|ui| {
            ui.label(if cary.len() == 1 { t!("Čára").into() } else { t!("Čáry ({0})", cary.len()) });
            for op in OPERACE {
                if ui.selectable_label(ted(op), popis(ui, op)).clicked() {
                    nova = Some(op);
                }
            }
        });
        ui.weak(t!("Další čáry přidáš se Shiftem."));
        let popis = if cary.len() == 1 { t!("Smazat čáru") } else { t!("Smazat čáry") };
        if ui.button(popis).on_hover_text(t!("Delete. Zbytek objektu zůstane.")).clicked() {
            self.smaz_vybrane();
            return;
        }
        if let (Some(op), Some(o)) = (nova, self.projekt.objekty.iter_mut().find(|p| p.id == o.id)) {
            o.nastav_cary(&cary, op);
        }
    }

    fn cast_barvy(&mut self, ui: &mut Ui) {
        let mut pocty: BTreeMap<Option<Barva>, usize> = BTreeMap::new();
        for o in self.projekt.objekty.iter().filter(|o| o.operace.is_none()) {
            for c in o.cary.iter() {
                *pocty.entry(c.barva).or_default() += 1;
            }
        }
        if pocty.is_empty() {
            ui.weak(t!("Červená řez, modrá rýha, zelená tužka."));
            return;
        }
        egui::Grid::new("barvy").num_columns(3).show(ui, |ui| {
            for (b, n) in pocty {
                let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                if let Some(Barva(cr, cg, cb)) = b {
                    ui.painter().rect_filled(r, 3.0, egui::Color32::from_rgb(cr, cg, cb));
                }
                ui.painter().rect_stroke(r, 3.0, ui.visuals().widgets.noninteractive.fg_stroke, egui::StrokeKind::Inside);
                ui.label(format!("{} ({n}×)", nazev_barvy(b)));
                match b {
                    None => {
                        ui.label(t!("nastav u objektu"));
                    }
                    Some(b) => {
                        let ted = self.projekt.operace_barvy(Some(b));
                        let text = ted.map_or(RichText::new(t!("vyber…")).color(ui.visuals().error_fg_color), |o| popis(ui, o));
                        ComboBox::from_id_salt(b).width(80.0).selected_text(text).show_ui(ui, |ui| {
                            for o in OPERACE {
                                if ui.selectable_label(ted == Some(o), popis(ui, o)).clicked() {
                                    if b.operace() == Some(o) {
                                        self.projekt.barvy.remove(&b);
                                    } else {
                                        self.projekt.barvy.insert(b, o);
                                    }
                                }
                            }
                        });
                    }
                }
                ui.end_row();
            }
        });
    }

    fn cast_material(&mut self, ui: &mut Ui) {
        let m = &mut self.projekt.material;
        ComboBox::from_id_salt("materialy").width(200.0).height(400.0).selected_text(nazev(&m.nazev)).show_ui(ui, |ui| {
            for k in &self.materialy {
                if ui.selectable_label(k.nazev == m.nazev, nazev(&k.nazev)).clicked() {
                    *m = k.clone();
                }
            }
        });
        ui.add_space(4.0);
        hodnoty(ui, m);
        ui.add_space(4.0);
        let m = self.projekt.material.clone();
        match self.materialy.iter().position(|k| k.nazev == m.nazev) {
            Some(i) if self.materialy[i] == m => {}
            Some(i) => {
                ui.weak(if self.projekt.pocet_podlozek() > 1 { t!("Hodnoty jsou změněné jen na téhle podložce.") } else { t!("Hodnoty jsou změněné jen v tomhle projektu.") });
                ui.horizontal(|ui| {
                    if ui.button(t!("Vrátit")).on_hover_text(t!("Hodnoty z materiálu")).clicked() {
                        self.projekt.material = self.materialy[i].clone();
                    }
                    if ui.button(t!("Uložit do materiálu")).clicked() {
                        self.materialy[i] = m;
                        self.uloz_materialy();
                    }
                });
            }
            None => {
                ui.weak(t!("Tenhle materiál je jen v projektu."));
                if ui.button(t!("Přidat do mých materiálů")).clicked() {
                    self.materialy.push(m);
                    self.uloz_materialy();
                }
            }
        }
        if ui.button(t!("Moje materiály…")).on_hover_text(t!("Přidat, upravit nebo smazat")).clicked() {
            self.knihovna = Some(knihovna::Dialog::novy(&self.materialy, &self.projekt.material.nazev));
        }
    }
}

/// Síly, rychlosti, průchody a posun nože jednoho materiálu.
pub fn hodnoty(ui: &mut Ui, m: &mut Material) {
    egui::Grid::new("nastroje").num_columns(4).show(ui, |ui| {
        for t in ["", t!("Síla"), t!("Rychlost"), t!("Průchodů")] {
            ui.label(t);
        }
        ui.end_row();
        nastroj(ui, Operace::Rez, &mut m.rez);
        for (o, n) in [(Operace::Ryha, &mut m.ryha), (Operace::Tuzka, &mut m.tuzka)] {
            match n {
                Some(n) => nastroj(ui, o, n),
                None => {
                    ui.label(popis(ui, o));
                    // Vyzkoušené hodnoty nemáme, proto začíná nízko.
                    if ui.button(t!("Nastavit")).on_hover_text(t!("Hodnoty najdi zkouškou na odřezku")).clicked() {
                        *n = Some(Nastroj { sila: 50, rychlost: 100, pruchodu: 1 });
                    }
                    ui.end_row();
                }
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(t!("Posun ostří nože"));
        ui.add(DragValue::new(&mut m.posun).speed(0.01).range(0.0..=1.0).fixed_decimals(2).suffix(" mm"))
            .on_hover_text(t!("Zakulacené rohy: přidej. Ouška v rozích: uber."));
    });
}

fn nastroj(ui: &mut Ui, o: Operace, n: &mut Nastroj) {
    ui.label(popis(ui, o));
    ui.add(DragValue::new(&mut n.sila).range(mez_sily(o)).suffix(" g").update_while_editing(false));
    ui.add(DragValue::new(&mut n.rychlost).range(MEZ_RYCHLOSTI).update_while_editing(false));
    ui.add(DragValue::new(&mut n.pruchodu).range(1..=10).update_while_editing(false));
    ui.end_row();
}

pub fn velke_pismeno(t: &str) -> String {
    let mut z = t.chars();
    z.next().map_or(String::new(), |c| c.to_uppercase().chain(z).collect())
}
