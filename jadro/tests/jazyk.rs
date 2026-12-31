//! Úplnost překladů. Jazyk je společný pro celý program, proto ho přepíná jen jeden test.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jadro::jazyk::{self, JAZYKY};
use jadro::t;

/// Klíče ze všech `t!("…")` a `klic!("…")` ve zdrojovém kódu.
fn klice_z_kodu() -> BTreeSet<String> {
    let koren = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut klice = BTreeSet::new();
    for slozka in ["jadro/src", "okno/src"] {
        for s in std::fs::read_dir(koren.join(slozka)).unwrap() {
            let cesta = s.unwrap().path();
            if cesta.ends_with("jazyk.rs") {
                continue; // jen příklady v popisu
            }
            let kod = std::fs::read_to_string(&cesta).unwrap();
            for makro in ["t!(", "klic!("] {
                for (i, _) in kod.match_indices(makro) {
                    // Ne `format!(`.
                    if kod[..i].ends_with(|z: char| z.is_alphanumeric() || z == '_') {
                        continue;
                    }
                    let za = kod[i + makro.len()..].trim_start();
                    let Some(text) = za.strip_prefix('"') else { continue };
                    let mut konec = 0;
                    while !text[konec..].starts_with('"') {
                        konec += if text[konec..].starts_with('\\') { 2 } else { text[konec..].chars().next().unwrap().len_utf8() };
                    }
                    // Zápis řetězce je u nás v Rustu i v JSON stejný.
                    klice.insert(serde_json::from_str(&format!("\"{}\"", &text[..konec])).unwrap());
                }
            }
        }
    }
    klice
}

/// Čísla ve složených závorkách.
fn mista(t: &str) -> BTreeSet<&str> {
    t.split('{').skip(1).filter_map(|c| c.split_once('}')).map(|c| c.0).collect()
}

#[test]
fn preklady_jsou_uplne() {
    let mut klice = klice_z_kodu();
    assert!(klice.len() > 300, "{}", klice.len());
    klice.extend(jazyk::nazvy().map(String::from));
    let slozka = Path::new(env!("CARGO_MANIFEST_DIR")).join("../jazyky");
    for s in std::fs::read_dir(slozka).unwrap() {
        let cesta = s.unwrap().path();
        let kod = cesta.file_stem().unwrap().to_str().unwrap();
        assert!(JAZYKY.iter().any(|j| j.kod == kod), "{kod} chybí v JAZYKY");
        let t: BTreeMap<String, String> = serde_json::from_str(&std::fs::read_to_string(&cesta).unwrap()).unwrap();
        for (k, v) in &t {
            assert!(klice.contains(k), "{kod}: přebytečný text {k:?}");
            assert!(!v.is_empty() && mista(k) == mista(v), "{kod}: {k:?} -> {v:?}");
        }
        // Ostatní jazyky smí být rozdělané, doplní je angličtina.
        if kod == "en" {
            let chybi: Vec<_> = klice.iter().filter(|k| !t.contains_key(*k)).collect();
            assert!(chybi.is_empty(), "bez překladu: {chybi:#?}");
        }
    }
}

#[test]
fn prepnuti() {
    assert_eq!(t!("Část {0} z {1}", 1, "{0}"), "Část 1 z {0}");
    assert!(jazyk::nastav("en"));
    assert!(!jazyk::nastav("en"));
    assert_eq!(t!("Uložit"), "Save");
    assert_eq!(t!("Část {0} z {1}", 1, 2), "Part 1 of 2");
    assert_eq!(t!("Tohle v překladu není"), "Tohle v překladu není");
    assert_eq!((jazyk::nazev("Papír"), jazyk::nazev("Můj papír"), jazyk::nazev("Konec")), ("Paper", "Můj papír", "Konec"));
    assert_eq!(jadro::operace::Operace::Rez.to_string(), "cut");
    // Do souborů jdou názvy dál česky.
    assert_eq!(jadro::materialy::vychozi()[0].nazev, "Papír");
    jazyk::nastav("cs");
    assert_eq!(t!("Uložit"), "Uložit");
    for (s, j) in [("cs_CZ.UTF-8", "cs"), ("cs-CZ", "cs"), ("sk-SK", "cs"), ("en_US", "en"), ("de-DE", "en"), ("", "en"), ("C", "en")] {
        assert_eq!(jazyk::pro_system(s), j, "{s}");
    }
}
