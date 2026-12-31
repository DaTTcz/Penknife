//! Náhled dráhy jako SVG, aby šel výsledek zkontrolovat bez plotru.

use std::fmt::Write;

use crate::PODLOZKA_MM;
use crate::geometrie::bod;
use crate::operace::Operace;
use crate::uloha::Davka;

pub fn svg(davky: &[Davka]) -> String {
    let p = PODLOZKA_MM;
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{p}mm\" height=\"{p}mm\" viewBox=\"0 0 {p} {p}\" fill=\"none\" stroke-width=\"0.2\">\n\
         <rect width=\"{p}\" height=\"{p}\" fill=\"#fff\" stroke=\"#999\"/>\n"
    );
    for i in 1..=30 {
        let _ = writeln!(s, "<path d=\"M{0} 0V{p}M0 {0}H{p}\" stroke=\"#ddd\" stroke-width=\"0.1\"/>", i * 10);
    }
    for davka in davky {
        let mut poloha = bod(0.0, 0.0);
        let mut poradi = 0;
        for tah in &davka.tahy {
            let z = tah.osa[0];
            let _ = writeln!(
                s,
                "<path d=\"M{:.3} {:.3}L{:.3} {:.3}\" stroke=\"#aaa\" stroke-dasharray=\"1 1\"/>",
                poloha.x, poloha.y, z.x, z.y
            );
            let barva = match tah.operace {
                Operace::Rez => "#d00000",
                Operace::Ryha => "#0000d0",
                _ => "#008000",
            };
            let body: String = tah.osa.iter().map(|b| format!("{:.3},{:.3} ", b.x, b.y)).collect();
            poradi += 1;
            let _ = writeln!(
                s,
                "<polyline points=\"{}\" stroke=\"{barva}\"/>\n<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"2.5\" fill=\"{barva}\">{poradi}</text>",
                body.trim_end(), z.x + 0.6, z.y - 0.6
            );
            poloha = *tah.osa.last().unwrap();
        }
    }
    s + "</svg>\n"
}
