//! Světlý a tmavý vzhled, jazyk a okno Nastavení.

use std::sync::OnceLock;

use eframe::egui::{self, Color32, ComboBox, Theme, ThemePreference};
use jadro::jazyk::{self, JAZYKY};
use serde::{Deserialize, Serialize};

use crate::Okno;
use crate::nastaveni::Nastaveni;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vzhled {
    #[default]
    System,
    Svetly,
    Tmavy,
}

fn jazyk_systemu() -> &'static str {
    static J: OnceLock<&'static str> = OnceLock::new();
    J.get_or_init(|| jazyk::pro_system(&sys_locale::get_locale().unwrap_or_default()))
}

/// Vrací, jestli se změnil jazyk, a hotové texty je tak potřeba zahodit.
pub fn nastav_jazyk(n: &Nastaveni) -> bool {
    jazyk::nastav(n.jazyk.as_deref().unwrap_or(jazyk_systemu()))
}

pub fn nastav_vzhled(ctx: &egui::Context, v: Vzhled) {
    #[cfg(target_os = "linux")]
    if let Some(t) = system::vzhled() {
        ctx.options_mut(|o| o.fallback_theme = t);
    }
    ctx.set_theme(match v {
        Vzhled::System => ThemePreference::System,
        Vzhled::Svetly => ThemePreference::Light,
        Vzhled::Tmavy => ThemePreference::Dark,
    });
}

/// Jednou pro každé okno. Výchozí barvy hlášek a slabšího textu jsou špatně čitelné.
pub fn priprav(ctx: &egui::Context, n: &Nastaveni) {
    let mut v = Theme::Light.default_visuals();
    v.warn_fg_color = Color32::from_rgb(0xa6, 0x4b, 0x00);
    v.error_fg_color = Color32::from_rgb(0xc0, 0x1c, 0x1c);
    v.weak_text_color = Some(Color32::from_gray(0x68));
    ctx.set_visuals_of(Theme::Light, v);
    let mut v = Theme::Dark.default_visuals();
    v.error_fg_color = Color32::from_rgb(0xff, 0x7b, 0x72);
    v.weak_text_color = Some(Color32::from_gray(0x90));
    ctx.set_visuals_of(Theme::Dark, v);
    #[cfg(target_os = "linux")]
    system::prekresluj(ctx);
    nastav_vzhled(ctx, n.vzhled);
}

/// Linuxu se na vzhled ptá přes portál plochy, okno samo ho tam nezjistí.
#[cfg(target_os = "linux")]
pub mod system {
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    use eframe::egui::{Context, Theme};
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    /// Jako v portálu: 0 = nezadáno, 1 = tmavý, 2 = světlý.
    static VZHLED: AtomicU8 = AtomicU8::new(0);
    static OKNO: Mutex<Option<Context>> = Mutex::new(None);
    const SKUPINA: &str = "org.freedesktop.appearance";
    const KLIC: &str = "color-scheme";

    pub fn vzhled() -> Option<Theme> {
        match VZHLED.load(Ordering::Relaxed) {
            1 => Some(Theme::Dark),
            2 => Some(Theme::Light),
            _ => None,
        }
    }

    pub fn prekresluj(ctx: &Context) {
        *OKNO.lock().unwrap() = Some(ctx.clone());
    }

    /// Zjistí vzhled a hlídá jeho změny. Na odpověď čeká jen chvilku, ať se program neotevírá pozdě.
    pub fn sleduj() {
        let (posli, cekej) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = hlidej(&posli);
        });
        let _ = cekej.recv_timeout(Duration::from_millis(300));
    }

    fn hlidej(hotovo: &mpsc::Sender<()>) -> zbus::Result<()> {
        let c = Connection::session()?;
        let p = Proxy::new(&c, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings")?;
        let zmeny = p.receive_signal("SettingChanged")?;
        if let Ok(v) = p.call::<_, _, OwnedValue>("Read", &(SKUPINA, KLIC)) {
            zapis(&v);
        }
        let _ = hotovo.send(());
        for z in zmeny {
            if let Ok((s, k, v)) = z.body().deserialize::<(String, String, Value)>()
                && (s.as_str(), k.as_str()) == (SKUPINA, KLIC)
            {
                zapis(&v);
            }
        }
        Ok(())
    }

    fn zapis(v: &Value) {
        match v {
            Value::Value(v) => zapis(v), // starší portál hodnotu balí dvakrát
            Value::U32(n) => {
                VZHLED.store((*n).min(2) as u8, Ordering::Relaxed);
                if let Some(c) = &*OKNO.lock().unwrap() {
                    c.request_repaint();
                }
            }
            _ => {}
        }
    }
}

impl Okno {
    pub fn dialog_nastaveni(&mut self, ctx: egui::Context) {
        if !self.okno_nastaveni {
            return;
        }
        let mut n = self.nastaveni.clone();
        let r = egui::Modal::new(egui::Id::unique("nastaveni")).show(&ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(t!("Nastavení"));
            ui.add_space(8.0);
            egui::Grid::new("nastaveni programu").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(t!("Vzhled"));
                ui.horizontal(|ui| {
                    for (v, popis) in
                        [(Vzhled::System, t!("podle systému")), (Vzhled::Svetly, t!("světlý")), (Vzhled::Tmavy, t!("tmavý"))]
                    {
                        ui.selectable_value(&mut n.vzhled, v, popis);
                    }
                });
                ui.end_row();
                ui.label(t!("Jazyk"));
                let system = t!("podle systému");
                let zvoleny = n.jazyk.as_deref().and_then(|k| JAZYKY.iter().find(|j| j.kod == k));
                ComboBox::from_id_salt("jazyk").width(180.0).selected_text(zvoleny.map_or(system, |j| j.nazev)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut n.jazyk, None, system);
                    for j in JAZYKY {
                        ui.selectable_value(&mut n.jazyk, Some(j.kod.into()), j.nazev);
                    }
                });
                ui.end_row();
            });
            ui.add_space(10.0);
            ui.button(t!("Zavřít")).clicked()
        });
        if n != self.nastaveni {
            self.nastaveni = n;
            if nastav_jazyk(&self.nastaveni) {
                self.zahod_texty();
            }
            if let Err(e) = self.nastaveni.uloz() {
                self.chyba(e);
            }
        }
        if r.inner || r.should_close() {
            self.okno_nastaveni = false;
        }
    }

    /// Hotové hlášky jsou v předchozím jazyku.
    fn zahod_texty(&mut self) {
        self.zprava = None;
        self.upozorneni.clear();
        self.davky_plati = false;
        self.ctx.request_repaint();
    }
}
