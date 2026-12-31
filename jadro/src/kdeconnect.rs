//! KDE Connect umí hledat telefony přes Bluetooth a dělá to pořád dokola.
//! Spojení s plotrem to ruší, proto jde jeho Bluetooth odsud vypnout.
//! Novější KDE Connect ho má ze stejného důvodu vypnuté sám.

use std::time::Duration;

use zbus::blocking::{Connection, Proxy, connection, fdo::DBusProxy};

const SLUZBA: &str = "org.kde.kdeconnect";

fn daemon() -> Option<(Connection, Proxy<'static>)> {
    let c = connection::Builder::session().and_then(|b| b.method_timeout(Duration::from_secs(3)).build()).ok()?;
    // Dotaz přímo na službu by KDE Connect spustil.
    if !DBusProxy::new(&c).ok()?.name_has_owner(SLUZBA.try_into().ok()?).ok()? {
        return None;
    }
    let p = Proxy::new(&c, SLUZBA, "/modules/kdeconnect", "org.kde.kdeconnect.daemon").ok()?;
    Some((c, p))
}

/// Jméno způsobu spojení přes Bluetooth a jestli je zapnutý.
fn bluetooth(radky: &[String]) -> Option<(String, bool)> {
    // „jméno|enabled“, v novějších verzích „popis|jméno|enabled“.
    radky.iter().find_map(|r| {
        let (zacatek, stav) = r.rsplit_once('|')?;
        let jmeno = zacatek.rsplit('|').next()?;
        jmeno.to_lowercase().contains("bluetooth").then(|| (jmeno.to_string(), stav == "enabled"))
    })
}

fn zjisti(p: &Proxy) -> Option<(String, bool)> {
    bluetooth(&p.call::<_, _, Vec<String>>("linkProviders", &()).ok()?)
}

/// Jestli KDE Connect používá Bluetooth. `None` = neběží nebo to neumí říct.
pub fn zapnute() -> Option<bool> {
    zjisti(&daemon()?.1).map(|b| b.1)
}

/// Zapne nebo vypne v KDE Connect jen Bluetooth. Pamatuje si to sám.
pub fn nastav(zapnout: bool) -> Result<(), String> {
    let zmena = || {
        let (_c, p) = daemon()?;
        let (jmeno, _) = zjisti(&p)?;
        p.call_method("setLinkProviderState", &(jmeno, zapnout)).ok()?;
        (zjisti(&p)?.1 == zapnout).then_some(())
    };
    zmena().ok_or_else(|| t!("KDE Connect nastavení nezměnil. Zkus to v jeho vlastním nastavení.").into())
}

#[cfg(test)]
mod testy {
    use super::bluetooth;

    #[test]
    fn stav_ze_starsi_i_novejsi_verze() {
        let b = |r: &[&str]| bluetooth(&r.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(b(&["BluetoothLinkProvider|enabled", "LanLinkProvider|enabled"]), Some(("BluetoothLinkProvider".into(), true)));
        assert_eq!(b(&["Bluetooth (beta)|bluetooth|disabled", "LAN|lan|enabled"]), Some(("bluetooth".into(), false)));
        assert_eq!(b(&["LanLinkProvider|enabled"]), None);
    }
}
