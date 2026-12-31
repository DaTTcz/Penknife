//! Příkazová řádka: jedno SVG → dráha → plotr.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Parser;
use jadro::geometrie::{Mez, bod};
use jadro::operace::{Barva, Operace};
use jadro::pripojeni::{Pripojeni, Stroj};
use jadro::projekt::{Objekt, Projekt, nazev_barvy};
use jadro::uloha::{Material, Nastroj};
use jadro::{bluetooth, nahled, svg, uloha, usb};

/// Pošle kresbu z Inkscapu do řezacího plotru VEVOR Smart3.
///
/// Červená = řez, modrá = rýha, zelená = tužka. Bez --odeslat se jen
/// spočítá dráha a plotru se nic nepošle.
#[derive(Parser)]
#[command(name = env!("CARGO_BIN_NAME"), version)]
struct Volby {
    /// Soubor SVG
    #[arg(required_unless_present_any = ["zkouska", "zkouska_ryhy", "zkouska_silne_ryhy", "zkouska_bt"])]
    soubor: Option<PathBuf>,
    /// Místo kresby vyřízne zkoušku nože: 16 čtverců s různým posunem a silou
    #[arg(long, conflicts_with_all = ["soubor", "sila", "posun", "pruchodu", "x", "y", "barva"])]
    zkouska: bool,
    /// Místo kresby vyřízne zkoušku rýhy: 8 kartiček s různou silou a počtem průchodů
    #[arg(long, conflicts_with_all = ["soubor", "zkouska", "sila", "rychlost", "posun", "pruchodu", "x", "y", "barva"])]
    zkouska_ryhy: bool,
    /// Totéž se silami 300 až 430 pro tuhý papír
    #[arg(long, conflicts_with_all = ["soubor", "zkouska", "zkouska_ryhy", "sila", "rychlost", "posun", "pruchodu", "x", "y", "barva"])]
    zkouska_silne_ryhy: bool,
    /// Zkouška řezu, rychlosti a zastavení přes Bluetooth. Před řezem se zeptá.
    #[arg(long, conflicts_with_all = ["soubor", "zkouska", "zkouska_ryhy", "zkouska_silne_ryhy", "sila", "rychlost", "posun", "pruchodu", "x", "y", "barva", "port"])]
    zkouska_bt: bool,
    /// Posun kresby doprava v mm
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    x: f64,
    /// Posun kresby dolů v mm
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    y: f64,
    /// Operace pro další barvu, např. --barva "#000000=rez" (rez, ryha, tuzka, nic)
    #[arg(long, value_name = "BARVA=OPERACE", value_parser = prirazeni)]
    barva: Vec<(Barva, Operace)>,
    /// Síla řezu v gramech
    #[arg(long, default_value_t = 180)]
    sila: u32,
    /// Rychlost řezu
    #[arg(long, default_value_t = 100)]
    rychlost: u32,
    /// Počet průchodů řezu
    #[arg(long, default_value_t = 1)]
    pruchodu: u32,
    /// Posun ostří nože v mm
    #[arg(long, default_value_t = 0.40)]
    posun: f64,
    /// Síla rýhování v gramech, povinná, když je v kresbě modrá
    #[arg(long)]
    sila_ryhy: Option<u32>,
    /// Síla tužky v gramech, povinná, když je v kresbě zelená
    #[arg(long)]
    sila_tuzky: Option<u32>,
    /// Rychlost rýhy a tužky
    #[arg(long, default_value_t = 100)]
    rychlost_leveho: u32,
    /// Uloží data pro plotr do souboru
    #[arg(long, value_name = "SOUBOR")]
    hpgl: Option<PathBuf>,
    /// Uloží obrázek dráhy (SVG)
    #[arg(long, value_name = "SOUBOR")]
    nahled: Option<PathBuf>,
    /// Pošle úlohu do plotru. Před řezem se zeptá.
    #[arg(long)]
    odeslat: bool,
    #[arg(long, default_value = usb::PORT)]
    port: String,
    /// Pošle úlohu přes Bluetooth. Bez adresy si plotr najde.
    #[arg(long, value_name = "ADRESA", num_args = 0..=1, conflicts_with = "port")]
    bluetooth: Option<Option<bluetooth::Adresa>>,
}

/// Za jak dlouho se zastaví druhá část zkoušky Bluetooth.
const PO_ZASTAVENI: Duration = Duration::from_secs(5);

fn prirazeni(s: &str) -> Result<(Barva, Operace), String> {
    let (b, o) = s.split_once('=').ok_or("čekám tvar #rrggbb=operace")?;
    Ok((b.parse()?, o.parse()?))
}

fn main() -> ExitCode {
    match beh(Volby::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Chyba: {e}");
            ExitCode::FAILURE
        }
    }
}

fn beh(v: Volby) -> Result<(), String> {
    let davky = match &v.soubor {
        Some(s) => z_kresby(&v, s)?,
        None if v.zkouska_bt => {
            println!("Zkouška Bluetooth, stačí papír 100 × 100 mm s rohem v počátku podložky.");
            println!("Vlevo rýhovací hrot, vpravo nůž. Napřed plotr orýhuje a vyřízne dvě kartičky.");
            println!("Pak pojede jen rýhovací hrot a program ho po {} s sám zastaví.", PO_ZASTAVENI.as_secs());
            uloha::zkouska_bt(&Material::default())?.into()
        }
        None if v.zkouska_ryhy || v.zkouska_silne_ryhy => {
            let zkouska = if v.zkouska_silne_ryhy { uloha::ZKOUSKA_SILNE_RYHY } else { uloha::ZKOUSKA_RYHY };
            let sily: Vec<String> = zkouska.iter().map(|s| s.to_string()).collect();
            println!("Zkouška rýhy, stačí papír 100 × 100 mm s rohem v počátku podložky.");
            println!("Osm kartiček s rýhou uprostřed. Síla shora dolů: {}", sily.join(", "));
            println!("Vlevo jeden průchod, vpravo dva.");
            vec![uloha::zkouska_ryhy(&Material::default(), zkouska)?]
        }
        None => {
            println!("16 čtverců 10 × 10 mm, stačí papír 100 × 100 mm s rohem v počátku podložky. Posun zleva doprava:");
            for (i, sila) in uloha::ZKOUSKA_SILY.iter().enumerate() {
                for (j, posuny) in uloha::ZKOUSKA_POSUNY.chunks(4).enumerate() {
                    let p: Vec<String> = posuny.iter().map(|p| format!("{p:.2}")).collect();
                    println!("  {}. řada, síla {sila}: {} mm", 2 * i + j + 1, p.join("  "));
                }
            }
            vec![uloha::zkouska(v.rychlost)?]
        }
    };
    odesli(&v, &davky)
}

fn z_kresby(v: &Volby, soubor: &PathBuf) -> Result<Vec<uloha::Davka>, String> {
    let data = std::fs::read(soubor).map_err(|e| format!("{}: {e}", soubor.display()))?;
    let kresba = svg::nacti(&data)?;
    println!("Stránka {:.1} × {:.1} mm, čar: {}", kresba.sirka, kresba.vyska, kresba.cary.len());
    for u in &kresba.upozorneni {
        println!("Pozor: {u}");
    }
    let mut projekt = Projekt::default();
    projekt.barvy = v.barva.iter().copied().collect();
    let mut objekt = Objekt::z_kresby("", kresba.cary).ok_or("v kresbě nejsou žádné čáry")?;
    objekt.stred = bod(objekt.stred.x + v.x, objekt.stred.y + v.y);
    projekt.objekty.push(objekt);

    let nezname = projekt.nezname_barvy();
    if !nezname.is_empty() {
        let seznam: Vec<String> = nezname.iter().map(|(b, n)| format!("{} ({n}×)", nazev_barvy(*b))).collect();
        return Err(format!(
            "nevím, co s barvou {}. Přiřaď ji, např. --barva \"#000000=rez\", nebo ji vynech přes =nic. \
             Přechod nebo vzorek změň v Inkscapu na jednu barvu.",
            seznam.join(", ")
        ));
    }
    let cary = projekt.cary();
    if cary.is_empty() {
        return Err("v kresbě není nic k odeslání".into());
    }

    let levy = |sila: Option<u32>| sila.map(|sila| Nastroj { sila, rychlost: v.rychlost_leveho, pruchodu: 1 });
    let material = Material {
        nazev: String::new(),
        rez: Nastroj { sila: v.sila, rychlost: v.rychlost, pruchodu: v.pruchodu },
        posun: v.posun,
        ryha: levy(v.sila_ryhy),
        tuzka: levy(v.sila_tuzky),
    };
    let je = |o| cary.iter().any(|c| c.0 == o);
    if je(Operace::Ryha) && material.ryha.is_none() {
        return Err("v kresbě je rýha, zadej její sílu přes --sila-ryhy".into());
    }
    if je(Operace::Tuzka) && material.tuzka.is_none() {
        return Err("v kresbě je tužka, zadej její sílu přes --sila-tuzky".into());
    }

    for op in [Operace::Tuzka, Operace::Ryha, Operace::Rez] {
        let tvary = || cary.iter().filter(|c| c.0 == op);
        let Some(m) = Mez::z(tvary().flat_map(|c| c.1.body.iter().copied())) else { continue };
        println!(
            "{op:<5} {:>4}×, rozměr {:.2} × {:.2} mm, od {:.2}; {:.2} mm",
            tvary().count(), m.sirka(), m.vyska(), m.od.x, m.od.y
        );
    }

    uloha::sestav(&cary, &material)
}

fn odesli(v: &Volby, davky: &[uloha::Davka]) -> Result<(), String> {
    if let Some(s) = &v.hpgl {
        let text: Vec<String> = davky.iter().map(|d| d.hpgl()).collect();
        uloz(s, &text.join("\n"))?;
    }
    if let Some(s) = &v.nahled {
        uloz(s, &nahled::svg(davky))?;
    }
    if !v.odeslat && !v.zkouska_bt {
        println!("Plotru se nic neposlalo. Pro řez přidej --odeslat.");
        return Ok(());
    }

    let mut plotr = pripojeni(v)?.otevri(&mut || true)?;
    let vysledek = rez(v, davky, plotr.as_mut());
    if plotr.drz_spojeni() {
        if let Err(e) = &vysledek {
            eprintln!("\nChyba: {e}");
        }
        potvrd("Až plotr dojede, zmáčkni Enter. Do té doby program nezavírej. ")?;
    }
    vysledek
}

fn pripojeni(v: &Volby) -> Result<Pripojeni, String> {
    let adresa = match v.bluetooth {
        None if !v.zkouska_bt => return Ok(Pripojeni::Usb(v.port.clone())),
        a => a.flatten(),
    };
    if let Some(adresa) = adresa {
        return Ok(Pripojeni::Bluetooth(bluetooth::Zarizeni { nazev: adresa.to_string(), adresa, sparovane: false }));
    }
    let mut nalezene = bluetooth::najdi(false)?;
    if nalezene.is_empty() {
        println!("Hledám plotr přes Bluetooth, trvá to asi 10 s…");
        nalezene = bluetooth::najdi(true)?;
    }
    match nalezene.as_slice() {
        [] => Err("plotr se přes Bluetooth nenašel. Je zapnutý?".into()),
        [z] => {
            println!("Připojuji {}…", z.nazev);
            Ok(Pripojeni::Bluetooth(z.clone()))
        }
        v => {
            let seznam: Vec<String> = v.iter().map(|z| format!("{} {}", z.nazev, z.adresa)).collect();
            Err(format!("plotrů je víc, vyber jeden přes --bluetooth ADRESA: {}", seznam.join(", ")))
        }
    }
}

fn rez(v: &Volby, davky: &[uloha::Davka], plotr: &mut dyn Stroj) -> Result<(), String> {
    for (i, d) in davky.iter().enumerate() {
        let operace: Vec<String> = d.operace.iter().map(|o| o.to_string()).collect();
        println!("\nČást {} z {}: {}", i + 1, davky.len(), operace.join(", "));
        for o in &d.operace {
            match o {
                Operace::Rez if v.zkouska || v.zkouska_bt => println!("  pravý držák: nůž"),
                Operace::Rez => println!("  pravý držák: nůž, síla {}, rychlost {}", v.sila, v.rychlost),
                Operace::Ryha => println!("  levý držák: rýhovací hrot"),
                Operace::Tuzka => println!("  levý držák: tužka nebo pero"),
                Operace::Nic => {}
            }
        }
        let zastavit = v.zkouska_bt && i == 1;
        let otazka = if zastavit {
            "  Plotr dojel? Teď se zkouší zastavení, papír nech na místě. [ano]: "
        } else {
            "  Plotr dojel a nástroj v levém držáku je vyměněný? [ano]: "
        };
        if i > 0 && !potvrd(otazka)? {
            return Err("zrušeno, tahle část se neposlala".into());
        }
        plotr.priprav()?;
        if !potvrd("Plotr je připravený. Podložka zavedená, ruce pryč? Spustit [ano]: ")? {
            return Err("zrušeno, tahle část se neposlala".into());
        }
        println!("Posílám. Ctrl+C přeruší odesílání, okamžitě zastaví jen vypínač plotru.");
        let od = Instant::now();
        let vysledek = plotr.posli(&d.prikazy, &mut |n, celkem| {
            print!("\r  odesláno {} %", n * 100 / celkem);
            let _ = io::stdout().flush();
            !(zastavit && od.elapsed() > PO_ZASTAVENI)
        });
        match vysledek {
            Err(e) if zastavit && e == usb::preruseno() => {
                println!("\nZastaveno po {:.0} s, zvednutí nástroje plotr potvrdil po {:.0} s.", PO_ZASTAVENI.as_secs_f64(), od.elapsed().as_secs_f64());
                println!("Sleduj, kdy se plotr opravdu zastaví a jestli odjede do rohu.");
                return Ok(());
            }
            Err(e) => return Err(e),
            Ok(()) => println!("\nTrvalo to {:.0} s.", od.elapsed().as_secs_f64()),
        }
        println!("Odesláno. Plotr může ještě chvíli jet.");
    }
    Ok(())
}

fn uloz(cesta: &PathBuf, text: &str) -> Result<(), String> {
    std::fs::write(cesta, text).map_err(|e| format!("{}: {e}", cesta.display()))?;
    println!("Uloženo: {}", cesta.display());
    Ok(())
}

fn potvrd(otazka: &str) -> Result<bool, String> {
    print!("{otazka}");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut r = String::new();
    io::stdin().read_line(&mut r).map_err(|e| e.to_string())?;
    Ok(r.trim().eq_ignore_ascii_case("ano"))
}
