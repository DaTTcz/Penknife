//! Zástupce v nabídce programů pro přenosnou verzi v Linuxu.
//!
//! Na Waylandu si okno ikonku samo nastavit nemůže. Prostředí ji najde podle
//! zástupce, který se jmenuje stejně jako `app_id` okna. Balíčky .deb a .rpm
//! mají vlastního.

use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

const VZOR: &str = include_str!("../../baleni/linux/penknife.desktop");
const IKONA: &[u8] = include_bytes!("../../ikony/penknife-256.png");

/// Zapíše zástupce na `program`, `None` = program je z balíčku a zástupce ve
/// složce uživatele by ten z balíčku zakryl. Nezdar nevadí, jen chybí ikonka.
pub fn zapis(program: Option<&Path>) {
    let Some(data) = dirs::data_dir() else { return };
    let programy = data.join("applications");
    let zmena = match program {
        Some(p) => zapis_do(&data, p),
        None => fs::remove_file(programy.join("penknife.desktop")).map(|_| true),
    };
    if zmena.unwrap_or(false) {
        // KDE hledá ikonku při otevření okna, takže musí o zástupci vědět předem.
        let spust = |c: &mut Command| c.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        spust(Command::new("update-desktop-database").arg(programy));
        let _ = spust(&mut Command::new("kbuildsycoca6")) || spust(&mut Command::new("kbuildsycoca5"));
    }
}

/// Vrací, jestli se něco změnilo.
fn zapis_do(data: &Path, program: &Path) -> io::Result<bool> {
    let ikona = data.join("icons/hicolor/256x256/apps/penknife.png");
    // Celá cesta k ikoně, samotné jméno KDE ve složce uživatele nenajde.
    let zastupce: String = VZOR
        .lines()
        .map(|r| match r.split_once('=') {
            Some(("Exec", _)) => format!("Exec={} %F\n", v_uvozovkach(&program.display().to_string())),
            Some(("Icon", _)) => format!("Icon={}\n", ikona.display()),
            _ => format!("{r}\n"),
        })
        .collect();
    let a = zapis_zmenu(&ikona, IKONA)?;
    let b = zapis_zmenu(&data.join("applications/penknife.desktop"), zastupce.as_bytes())?;
    Ok(a || b)
}

fn zapis_zmenu(cesta: &Path, obsah: &[u8]) -> io::Result<bool> {
    if fs::read(cesta).is_ok_and(|o| o == obsah) {
        return Ok(false);
    }
    if let Some(s) = cesta.parent() {
        fs::create_dir_all(s)?;
    }
    fs::write(cesta, obsah).map(|_| true)
}

/// Cesta v poli `Exec`. Zpětné lomítko se čte dvakrát, jako text a jako příkaz.
fn v_uvozovkach(s: &str) -> String {
    let mut v = String::from("\"");
    for z in s.chars() {
        match z {
            '\\' => v.push_str("\\\\\\\\"),
            '"' | '`' | '$' => v.extend(["\\\\", z.encode_utf8(&mut [0; 4])]),
            '%' => v.push_str("%%"),
            _ => v.push(z),
        }
    }
    v + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zastupce_se_zapise_jen_po_zmene() {
        let d = std::env::temp_dir().join(format!("penknife-zastupce-{}", std::process::id()));
        let p = Path::new("/home/já/50% sleva/penknife");
        assert!(zapis_do(&d, p).unwrap());
        assert!(!zapis_do(&d, p).unwrap());
        assert!(zapis_do(&d, Path::new("/jinde/penknife")).unwrap());
        zapis_do(&d, p).unwrap();
        let t = fs::read_to_string(d.join("applications/penknife.desktop")).unwrap();
        assert!(t.contains("\nExec=\"/home/já/50%% sleva/penknife\" %F\n"), "{t}");
        assert!(t.contains(&format!("\nIcon={}/icons/hicolor/256x256/apps/penknife.png\n", d.display())));
        fs::remove_dir_all(d).unwrap();
    }
}
