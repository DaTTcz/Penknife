//! Úvodní obrazovka a okno O programu.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Pos2, Rect, RichText, TextureHandle, TextureOptions, Vec2, pos2};

use crate::aktualizace::VERZE;
use crate::nastaveni::Nastaveni;
use crate::{NAZEV, Okno, vzhled};

const LOGO: &[u8] = include_bytes!("../../ikony/penknife-512.png");
pub const REPOZITAR: &str = "https://github.com/DaTTcz/Penknife";
const TRVANI: Duration = Duration::from_millis(1600);
const ROZMER: Vec2 = Vec2::new(420.0, 320.0);

fn logo(ctx: &egui::Context) -> Option<TextureHandle> {
    let i = eframe::icon_data::from_png_bytes(LOGO).ok()?;
    let obraz = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
    let hladce = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
    Some(ctx.load_texture("logo", obraz, hladce))
}

/// Malé okno bez rámečku, vrátí se po jeho zavření. Je to samostatné okno, ne
/// zvětšené hlavní: na Waylandu si program polohu určit nesmí a hlavní okno by
/// po zvětšení zůstalo posunuté.
pub fn ukaz(ikona: Option<egui::IconData>, nastaveni: &Nastaveni) {
    let mut okno = egui::ViewportBuilder::default()
        .with_title(NAZEV)
        .with_app_id("penknife")
        .with_inner_size(ROZMER)
        .with_decorations(false)
        .with_resizable(false)
        .with_window_type(egui::X11WindowType::Splash);
    if let Some(i) = ikona {
        okno = okno.with_icon(i);
    }
    let volby = eframe::NativeOptions { viewport: okno, centered: true, ..Default::default() };
    let v = eframe::run_native(NAZEV, volby, Box::new(|cc| {
        vzhled::priprav(&cc.egui_ctx, nastaveni);
        Ok(Box::new(Obrazovka { logo: logo(&cc.egui_ctx), od: None }))
    }));
    if let Err(e) = v {
        eprintln!("{}", t!("Úvodní obrazovka se neukázala: {0}", e));
    }
}

struct Obrazovka {
    logo: Option<TextureHandle>,
    /// Začátek je první vykreslený snímek, ne start programu.
    od: Option<Instant>,
}

impl eframe::App for Obrazovka {
    /// Zmizí sama, po kliknutí nebo po klávese hned.
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let cas = self.od.get_or_insert_with(Instant::now).elapsed();
        let preskocit = ui.input(|i| {
            i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        });
        if cas >= TRVANI || preskocit {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ui.ctx().request_repaint_after(TRVANI - cas);
        let plocha = ui.ctx().content_rect();
        let (p, v) = (ui.painter().with_clip_rect(plocha), ui.visuals());
        p.rect(plocha, 0.0, v.panel_fill, v.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
        let nahore = plocha.center_top();
        if let Some(l) = &self.logo {
            let r = Rect::from_center_size(nahore + Vec2::new(0.0, 108.0), Vec2::splat(160.0));
            p.image(l.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        let text = |y: f32, t: &str, velikost: f32, barva: Color32| {
            p.text(nahore + Vec2::new(0.0, y), Align2::CENTER_CENTER, t, egui::FontId::proportional(velikost), barva);
        };
        text(218.0, NAZEV, 36.0, v.strong_text_color());
        text(252.0, t!("Program pro řezací plotr"), 15.0, v.text_color());
        text(284.0, &format!("{}   ·   DaTT.cz", t!("Verze {0}", VERZE)), 13.0, v.weak_text_color());
    }
}

/// Okno O programu.
#[derive(Default)]
pub struct OProgramu {
    pub otevreno: bool,
    logo: Option<TextureHandle>,
}

impl Okno {
    pub fn dialog_o_programu(&mut self, ctx: egui::Context) {
        if !self.o_programu.otevreno {
            return;
        }
        if self.o_programu.logo.is_none() {
            self.o_programu.logo = logo(&ctx);
        }
        let r = egui::Modal::new(egui::Id::unique("o programu")).show(&ctx, |ui| {
            ui.set_width(320.0);
            ui.vertical_centered(|ui| {
                if let Some(l) = &self.o_programu.logo {
                    ui.add(egui::Image::new(l).fit_to_exact_size(Vec2::splat(112.0)));
                }
                ui.heading(RichText::new(NAZEV).size(26.0));
                ui.label(t!("Verze {0}", VERZE));
                ui.add_space(8.0);
                ui.label(t!("Rozmístí kresby na podložku a pošle je do řezacího plotru VEVOR Smart3 jako řez, rýhu nebo tužku."));
                ui.add_space(8.0);
                ui.label(t!("Autor: David Trubka"));
                ui.hyperlink_to("DaTT.cz", "https://datt.cz");
                ui.hyperlink_to("github.com/DaTTcz/Penknife", REPOZITAR);
                ui.add_space(8.0);
                ui.weak("PolyForm Noncommercial License 1.0.0");
                ui.weak(t!("Postaveno v Rustu pomocí egui"));
                ui.add_space(10.0);
                ui.button(t!("Zavřít")).clicked()
            })
            .inner
        });
        if r.inner || r.should_close() {
            self.o_programu.otevreno = false;
        }
    }
}
