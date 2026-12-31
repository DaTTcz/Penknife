#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Okno: podložka, objekty, materiály a odeslání do plotru. Výpočty jsou v `jadro`.

#[macro_use]
extern crate jadro;

mod aktualizace;
mod ikony;
mod kdeconnect;
mod knihovna;
mod moje_tvary;
mod nastaveni;
mod odeslani;
mod panely;
mod pero;
mod platno;
mod podlozky;
mod plotr;
mod skladani;
mod soubory;
mod spirograf;
mod uvod;
mod vkladani;
mod vzhled;
#[cfg(target_os = "linux")]
mod zastupce;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use eframe::egui;
use jadro::projekt::Projekt;
use jadro::uloha::{self, Davka, Material};
use jadro::materialy;

pub const NAZEV: &str = "Penknife";

/// Co spustit po zavření okna, když se má přejít na novou verzi.
type PoZavreni = Arc<Mutex<Option<Command>>>;

fn main() -> eframe::Result {
    // Kontrola balíčků při vydání, okno se neotevře.
    if std::env::args_os().nth(1).is_some_and(|a| a == "--version") {
        println!("{NAZEV} {}", aktualizace::VERZE);
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    zastupce::zapis(aktualizace::pro_zastupce().as_deref());
    let ikona = eframe::icon_data::from_png_bytes(include_bytes!("../../ikony/penknife-128.png")).ok();
    // Načtení písem chvíli trvá, ať na něj první text nečeká.
    std::thread::spawn(jadro::text::pisma);
    let nastaveni = nastaveni::Nastaveni::nacti();
    vzhled::nastav_jazyk(&nastaveni);
    #[cfg(target_os = "linux")]
    vzhled::system::sleduj();
    if let Some(d) = dirs::config_dir().map(|d| d.join("penknife")) {
        let _ = std::fs::create_dir_all(&d);
        jadro::zaznam::zapni(d.join("spojeni.log"));
    }
    uvod::ukaz(ikona.clone(), &nastaveni);
    let mut okno = egui::ViewportBuilder::default()
        .with_app_id("penknife")
        .with_inner_size([1200.0, 820.0])
        .with_min_inner_size([800.0, 560.0]);
    if let Some(i) = ikona {
        okno = okno.with_icon(i);
    }
    let volby = eframe::NativeOptions { viewport: okno, ..Default::default() };
    let po_zavreni = PoZavreni::default();
    let p = po_zavreni.clone();
    let v = eframe::run_native(NAZEV, volby, Box::new(|cc| Ok(Box::new(Okno::nove(cc.egui_ctx.clone(), p, nastaveni)))));
    if let Some(mut c) = po_zavreni.lock().unwrap().take()
        && let Err(e) = c.spawn()
    {
        eprintln!("{}", t!("Nová verze se nespustila: {0}", e));
    }
    v
}

/// Co se má udělat, až uživatel rozhodne o neuložených změnách.
#[derive(Clone, PartialEq)]
enum PoUlozeni {
    Zavrit,
    /// Zavřít a spustit novou verzi.
    Restart,
    Novy,
    Otevrit(Option<PathBuf>),
}

struct Okno {
    ctx: egui::Context,
    projekt: Projekt,
    vybrane: BTreeSet<u64>,
    /// Označené čáry uvnitř jednoho vybraného objektu: id a čísla.
    cary: (u64, BTreeSet<usize>),
    /// Poslední stav zapsaný do historie. Změny se zapisují, až když se pustí myš.
    zapsany: Projekt,
    zpet: Vec<Projekt>,
    znovu: Vec<Projekt>,
    cesta: Option<PathBuf>,
    ulozeny: Projekt,
    materialy: Vec<Material>,
    platno: platno::Platno,
    nahled: bool,
    pero: pero::Pero,
    /// U čáry z pera ukázat body místo rohů pro zvětšení.
    uprav_body: bool,
    /// Dávky pro plotr k danému projektu, počítají se jen po změně.
    davky: (Projekt, Result<Vec<Davka>, String>),
    /// Chyba v dávkách je v současném jazyku.
    davky_plati: bool,
    zprava: Option<(String, bool)>,
    upozorneni: Vec<String>,
    /// Hledaný text ve výběru písma.
    hledane_pismo: String,
    zamek: bool,
    /// Rozmnožení: sloupců, řad a mezera v mm.
    kopie: (usize, usize, f64),
    soubory: soubory::Soubory,
    odeslani: Option<odeslani::Dialog>,
    kdeconnect: kdeconnect::KdeConnect,
    plotr: plotr::Plotr,
    knihovna: Option<knihovna::Dialog>,
    moje_tvary: Vec<moje_tvary::MujTvar>,
    dialog_tvaru: Option<moje_tvary::Dialog>,
    skladani: Option<skladani::Dialog>,
    spirograf: Option<spirograf::Dialog>,
    otazka: Option<PoUlozeni>,
    zavrit: bool,
    nastaveni: nastaveni::Nastaveni,
    okno_nastaveni: bool,
    titulek: String,
    aktualizace: aktualizace::Aktualizace,
    o_programu: uvod::OProgramu,
    po_zavreni: PoZavreni,
}

impl Okno {
    fn nove(ctx: egui::Context, po_zavreni: PoZavreni, nastaveni: nastaveni::Nastaveni) -> Self {
        vzhled::priprav(&ctx, &nastaveni);
        let projekt = Projekt::default();
        let mut o = Okno {
            soubory: soubory::Soubory::nove(ctx.clone()),
            aktualizace: aktualizace::Aktualizace::nove(ctx.clone()),
            o_programu: Default::default(),
            po_zavreni,
            ctx,
            vybrane: BTreeSet::new(),
            cary: Default::default(),
            zapsany: projekt.clone(),
            zpet: vec![],
            znovu: vec![],
            cesta: None,
            ulozeny: projekt.clone(),
            materialy: materialy::vychozi(),
            platno: Default::default(),
            nahled: false,
            pero: Default::default(),
            uprav_body: true,
            davky: (projekt.clone(), Ok(vec![])),
            davky_plati: true,
            zprava: None,
            upozorneni: vec![],
            hledane_pismo: String::new(),
            zamek: true,
            kopie: (2, 1, 5.0),
            odeslani: None,
            plotr: Default::default(),
            kdeconnect: Default::default(),
            knihovna: None,
            moje_tvary: vec![],
            dialog_tvaru: None,
            skladani: None,
            spirograf: None,
            otazka: None,
            zavrit: false,
            nastaveni,
            okno_nastaveni: false,
            titulek: String::new(),
            projekt,
        };
        match Self::cesta_materialu().map(|c| materialy::nacti(&c)) {
            Some(Ok(m)) if !m.is_empty() => o.materialy = m,
            Some(Err(e)) => o.chyba(e),
            _ => {}
        }
        o.nacti_moje_tvary();
        o.projekt.material = o.materialy[0].clone();
        o.zapsany = o.projekt.clone();
        o.ulozeny = o.projekt.clone();
        for c in std::env::args_os().skip(1) {
            o.otevri_soubor(PathBuf::from(c));
        }
        o
    }

    fn cesta_materialu() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("penknife").join("materialy.json"))
    }

    fn uloz_materialy(&mut self) {
        let v = match Self::cesta_materialu() {
            Some(c) => materialy::uloz(&c, &self.materialy),
            None => Err(t!("Nenašel jsem složku pro nastavení.").into()),
        };
        match v {
            Ok(()) => self.info(t!("Knihovna materiálů je uložená.")),
            Err(e) => self.chyba(e),
        }
    }

    fn info(&mut self, t: impl Into<String>) {
        self.zprava = Some((t.into(), false));
    }

    fn chyba(&mut self, t: impl Into<String>) {
        self.zprava = Some((t.into(), true));
    }

    fn zmeneno(&self) -> bool {
        self.projekt != self.ulozeny
    }

    /// Zapíše změnu do historie, jakmile je hotová (myš není stisknutá).
    fn zapis_historii(&mut self) {
        // Tažení myší i psaní do políčka je jeden krok, ne krok za každý znak.
        if !self.ctx.input(|i| i.pointer.any_down()) && !self.ctx.egui_wants_keyboard_input() {
            self.zapis_krok();
        }
    }

    fn zapis_krok(&mut self) {
        const NEJVYS: usize = 200;
        if self.projekt == self.zapsany {
            return;
        }
        self.zpet.push(std::mem::replace(&mut self.zapsany, self.projekt.clone()));
        if self.zpet.len() > NEJVYS {
            self.zpet.remove(0);
        }
        self.znovu.clear();
    }

    fn jde_zpet(&self) -> bool {
        !self.pero.body.is_empty() || !self.zpet.is_empty() || self.projekt != self.zapsany
    }

    fn krok_historie(&mut self, zpet: bool) {
        if zpet && self.pero.vrat_bod() {
            return;
        }
        self.zapis_krok(); // rozepsaný text
        let (z, na) = if zpet { (&mut self.zpet, &mut self.znovu) } else { (&mut self.znovu, &mut self.zpet) };
        if let Some(p) = z.pop() {
            na.push(std::mem::replace(&mut self.projekt, p));
            self.zapsany = self.projekt.clone();
            self.procisti_vyber();
            // Nevybraný prázdný text by se hned uklidil a smazal kroky dopředu.
            self.vybrane.extend(self.projekt.objekty.iter().filter(|o| o.cary.is_empty()).map(|o| o.id));
        }
    }

    fn procisti_vyber(&mut self) {
        let p = &self.projekt;
        self.vybrane.retain(|id| p.objekty.iter().any(|o| o.id == *id));
    }

    fn vymen_projekt(&mut self, p: Projekt, cesta: Option<PathBuf>) {
        self.projekt = p;
        self.zapsany = self.projekt.clone();
        self.ulozeny = self.projekt.clone();
        self.cesta = cesta;
        self.zpet.clear();
        self.znovu.clear();
        self.pero.body.clear();
        self.pero.zapnute = false;
        self.vybrane.clear();
        self.upozorneni.clear();
        self.zprava = None;
    }

    /// Označené čáry, a když žádné nejsou, celé vybrané objekty.
    fn smaz_vybrane(&mut self) {
        if let Some((id, cary)) = self.oznacene_cary().map(|(o, c)| (o.id, c.clone())) {
            self.vybrane = self.projekt.smaz_cary(id, &cary).into_iter().collect();
            self.cary.1.clear();
            return;
        }
        let v = std::mem::take(&mut self.vybrane);
        self.projekt.objekty.retain(|o| !v.contains(&o.id));
    }

    fn duplikuj(&mut self) {
        let ids: Vec<u64> = self.vybrane.iter().copied().collect();
        let mut nove = BTreeSet::new();
        for id in ids {
            if let Some(o) = self.projekt.objekty.iter().find(|o| o.id == id) {
                let mut k = o.clone();
                self.projekt.na_volne_misto(&mut k);
                nove.insert(self.projekt.pridej(k));
            }
        }
        if !nove.is_empty() {
            self.vybrane = nove;
        }
    }

    /// Co brání odeslání, nebo hotové dávky.
    fn prepocitej(&mut self) {
        if self.davky_plati && self.davky.0.aktivni() == self.projekt.aktivni() && self.davky.0 == self.projekt {
            return;
        }
        let nezname = self.projekt.nezname_barvy();
        let cary = self.projekt.cary();
        let v = if !nezname.is_empty() {
            Err(t!("Některé barvy nemají operaci. Vyber ji vpravo v části Barvy.").into())
        } else {
            uloha::sestav(&cary, &self.projekt.material)
                .map_err(|e| if e.contains(t!("chybí síla a rychlost")) { t!("{0}, nastav je vpravo v části Materiál", e) } else { e })
        };
        self.davky = (self.projekt.clone(), v);
        self.davky_plati = true;
    }

    fn zkratky(&mut self, ui: &egui::Ui) {
        use egui::{Key, KeyboardShortcut as Z, Modifiers as M};
        if self.odeslani.is_some() || self.plotr.otevreno || self.knihovna.is_some() || self.dialog_tvaru.is_some() || self.skladani.is_some() || self.spirograf.is_some() || self.otazka.is_some() || self.aktualizace.otevreno || self.o_programu.otevreno || self.okno_nastaveni {
            return;
        }
        let ctx = ui.ctx().clone();
        let z = |m, k| ctx.input_mut(|i| i.consume_shortcut(&Z::new(m, k)));
        if z(M::COMMAND | M::SHIFT, Key::S) {
            self.uloz(true);
        }
        if z(M::COMMAND, Key::S) {
            self.uloz(false);
        }
        if z(M::COMMAND, Key::O) {
            self.zeptej_se(PoUlozeni::Otevrit(None));
        }
        if z(M::COMMAND, Key::N) {
            self.zeptej_se(PoUlozeni::Novy);
        }
        if z(M::COMMAND, Key::I) {
            self.soubory.import();
        }
        if ctx.egui_wants_keyboard_input() {
            return; // píše se do políčka
        }
        if self.klavesy_pera(&ctx) {
            return;
        }
        for (k, o) in [(Key::PageUp, -1), (Key::PageDown, 1)] {
            if z(M::COMMAND, k)
                && let Some(i) = self.projekt.aktivni().checked_add_signed(o)
            {
                self.prepni_podlozku(i);
            }
        }
        if z(M::NONE, Key::P) {
            self.prepni_pero();
        }
        if z(M::COMMAND | M::SHIFT, Key::Z) || z(M::COMMAND, Key::Y) {
            self.krok_historie(false);
        }
        if z(M::COMMAND, Key::Z) {
            self.krok_historie(true);
        }
        if z(M::COMMAND, Key::D) {
            self.duplikuj();
        }
        for (k, vodorovne) in [(Key::H, true), (Key::V, false)] {
            if z(M::NONE, k) {
                self.projekt.zrcadli(|id| self.vybrane.contains(&id), vodorovne);
            }
        }
        if z(M::COMMAND, Key::A) {
            self.vybrane = self.projekt.objekty.iter().map(|o| o.id).collect();
        }
        if z(M::NONE, Key::Delete) || z(M::NONE, Key::Backspace) {
            self.smaz_vybrane();
        }
        if z(M::NONE, Key::Escape) {
            self.vybrane.clear();
            self.cary.1.clear();
        }
        for (k, dx, dy) in [
            (Key::ArrowLeft, -1.0, 0.0),
            (Key::ArrowRight, 1.0, 0.0),
            (Key::ArrowUp, 0.0, -1.0),
            (Key::ArrowDown, 0.0, 1.0),
        ] {
            for (m, krok) in [(M::SHIFT, 10.0), (M::NONE, 1.0)] {
                if z(m, k) {
                    self.posun_vybrane(dx * krok, dy * krok);
                }
            }
        }
    }

    fn posun_vybrane(&mut self, dx: f64, dy: f64) {
        for o in self.projekt.objekty.iter_mut().filter(|o| self.vybrane.contains(&o.id)) {
            o.stred.x += dx;
            o.stred.y += dy;
        }
    }
}

impl eframe::App for Okno {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        vzhled::nastav_vzhled(ui.ctx(), self.nastaveni.vzhled);
        if ui.input(|i| i.pointer.any_pressed()) {
            self.zapis_krok(); // dopsaný text je hotový krok, klepnutí začíná další
        }
        self.zpracuj_soubory();
        self.hlidej_plotr();
        self.hlidej_kdeconnect();
        self.zkratky(ui);

        egui::Panel::top("nabidka").show(ui, |ui| self.panel_nabidky(ui));
        egui::Panel::top("nastroje").show(ui, |ui| self.panel_nastroju(ui));
        egui::Panel::bottom("stav").show(ui, |ui| self.panel_stavu(ui));
        egui::Panel::right("vlastnosti").exact_size(290.0).resizable(false).show(ui, |ui| {
            egui::Panel::bottom("vystup").resizable(false).show(ui, |ui| self.panel_vystupu(ui));
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.panel_vlastnosti(ui));
        });
        egui::Panel::left("vkladani").exact_size(60.0).resizable(false).show(ui, |ui| self.panel_vkladani(ui));
        egui::Panel::top("podlozky").show(ui, |ui| self.panel_podlozek(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.kresli_platno(ui));

        self.dialog_odeslani(ui.ctx().clone());
        self.dialog_plotr(ui.ctx().clone());
        self.dialog_knihovna(ui.ctx().clone());
        self.dialog_moje_tvary(ui.ctx().clone());
        self.dialog_skladani(ui.ctx().clone());
        self.dialog_spirograf(ui.ctx().clone());
        self.dialog_aktualizace(ui.ctx().clone());
        self.dialog_o_programu(ui.ctx().clone());
        self.dialog_nastaveni(ui.ctx().clone());
        self.dialog_neulozeno(ui.ctx().clone());

        self.srovnej_objekty();
        self.zapis_historii();
        self.prepocitej();
        self.hlidej_zavreni(ui.ctx().clone());
    }
}
