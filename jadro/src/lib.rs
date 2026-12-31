//! Jádro programu pro řezací plotr VEVOR Smart3. Na okně nezávisí.
//!
//! SVG → [`svg::nacti`] → [`projekt::Projekt`] → [`uloha::sestav`] → [`odesilani`]
//!
//! Souřadnice jsou v mm, počátek vlevo nahoře, X doprava, Y dolů, stejně jako v SVG.

#[macro_use]
pub mod jazyk;

pub mod bluetooth;
#[cfg_attr(unix, path = "bt_linux.rs")]
#[cfg_attr(windows, path = "bt_windows.rs")]
mod bt;
mod cary;
pub mod draha;
pub mod geometrie;
#[cfg(unix)]
pub mod kdeconnect;
pub mod materialy;
pub mod moje_tvary;
pub mod nahled;
pub mod obrazek;
pub mod odesilani;
pub mod operace;
mod plochy;
pub mod pripojeni;
pub mod projekt;
#[cfg_attr(unix, path = "spojeni_unix.rs")]
#[cfg_attr(windows, path = "spojeni_windows.rs")]
mod spojeni;
pub mod skladani;
pub mod skupina;
pub mod svg;
pub mod text;
pub mod tvary;
pub mod uloha;
pub mod usb;
mod useky;
pub mod zaznam;

/// Strana podložky v mm (12 palců).
pub const PODLOZKA_MM: f64 = 304.8;
/// Jednotek plotru na 1 mm.
pub const JEDNOTEK_NA_MM: f64 = 40.0;
