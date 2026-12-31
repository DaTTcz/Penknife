//! Ikony levého sloupce. Kreslí se čarami, takže jsou ostré v každé velikosti.

use eframe::egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

#[derive(Clone, Copy)]
pub enum Ikona {
    Import,
    Tvary,
    Text,
    Pero,
    Spirograf,
}

const TLACITKO: f32 = 44.0;

pub fn tlacitko(ui: &mut Ui, ikona: Ikona, zapnute: bool) -> Response {
    let (r, odezva) = ui.allocate_exact_size(vec2(TLACITKO, TLACITKO), Sense::click());
    let v = ui.style().interact_selectable(&odezva, zapnute);
    let k = ui.painter();
    if zapnute || odezva.hovered() || odezva.is_pointer_button_down_on() {
        k.rect_filled(r, 6.0, v.bg_fill);
    }
    let barva = if zapnute || odezva.hovered() { v.fg_stroke.color } else { ui.visuals().text_color() };
    ikona.kresli(k, r, barva);
    odezva
}

impl Ikona {
    /// Souřadnice jsou v mřížce 24 × 24.
    fn kresli(self, k: &Painter, r: Rect, barva: Color32) {
        let m = 29.0 / 24.0;
        let b = |x: f32, y: f32| r.center() + vec2(x - 12.0, y - 12.0) * m;
        let c = Stroke::new(1.8, barva);
        let cara = |body: &[(f32, f32)]| k.add(Shape::line(body.iter().map(|p| b(p.0, p.1)).collect::<Vec<Pos2>>(), c));
        match self {
            Ikona::Import => {
                cara(&[(12.0, 3.0), (12.0, 15.0)]);
                cara(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
                cara(&[(3.0, 14.0), (3.0, 21.0), (21.0, 21.0), (21.0, 14.0)]);
            }
            Ikona::Tvary => {
                k.rect_stroke(Rect::from_two_pos(b(3.0, 3.0), b(14.0, 14.0)), 1.0, c, StrokeKind::Middle);
                k.circle_stroke(b(15.5, 15.5), 6.0 * m, c);
            }
            Ikona::Text => {
                cara(&[(4.0, 7.0), (4.0, 4.0), (20.0, 4.0), (20.0, 7.0)]);
                cara(&[(12.0, 4.0), (12.0, 20.0)]);
                cara(&[(8.5, 20.0), (15.5, 20.0)]);
            }
            Ikona::Spirograf => {
                // Pět protáhlých kliček kolem středu.
                let body = (0..=120).map(|i| {
                    let t = i as f32 / 120.0 * std::f32::consts::TAU;
                    let (r, u) = (6.2 + 3.6 * (5.0 * t).cos(), 2.0 * t - std::f32::consts::FRAC_PI_2);
                    b(12.0 + r * u.cos(), 12.0 + r * u.sin())
                });
                k.add(Shape::line(body.collect::<Vec<Pos2>>(), Stroke::new(1.5, barva)));
            }
            Ikona::Pero => {
                let obrys = [(3.0, 21.0), (4.5, 15.5), (16.5, 3.5), (20.5, 7.5), (8.5, 19.5)];
                k.add(Shape::closed_line(obrys.iter().map(|p| b(p.0, p.1)).collect(), c));
                cara(&[(4.5, 15.5), (8.5, 19.5)]);
                cara(&[(13.5, 6.5), (17.5, 10.5)]);
            }
        }
    }
}

/// Šipka tlačítek Zpět a Dopředu, `stred` je její střed.
pub fn historie(k: &Painter, stred: Pos2, barva: Color32, zpet: bool) {
    let bod = |x: f32, y: f32| stred + vec2(if zpet { x } else { -x }, y);
    let cara = Stroke::new(1.6, barva);
    // Rovná část a půlkruh dolů, na začátku hrot.
    let mut oblouk = vec![bod(-6.0, -2.0)];
    oblouk.extend((0..=8).map(|i| {
        let u = std::f32::consts::PI * (i as f32 / 8.0 - 0.5);
        bod(2.5 + 3.5 * u.cos(), 1.5 + 3.5 * u.sin())
    }));
    oblouk.push(bod(-1.0, 5.0));
    k.line(oblouk, cara);
    k.line(vec![pos2(bod(-2.5, 0.0).x, stred.y - 5.5), bod(-6.0, -2.0), bod(-2.5, 1.5)], cara);
}
