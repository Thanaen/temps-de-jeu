//! Premier jour de la semaine et format des heures selon la locale glibc de
//! la personne (`LC_TIME`), sans changer celle du processus.
#![allow(unsafe_code)]

use std::ffi::CStr;

use tdj_core::platform::{HourCycle, Weekday};

use crate::linux_rules::{first_weekday, hour_cycle, time_locale};

/// Valeurs de `<langinfo.h>` (glibc), absentes du crate `libc` :
/// `_NL_ITEM(__LC_TIME, 102)` et `_NL_ITEM(__LC_TIME, 104)`.
const NL_TIME_WEEK_1STDAY: libc::nl_item = (libc::LC_TIME << 16) | 102;
const NL_TIME_FIRST_WEEKDAY: libc::nl_item = (libc::LC_TIME << 16) | 104;

/// Lit la locale des dates de la personne, `None` si elle manque, n'est pas
/// installée, ou si c'est `C`.
fn with_time_locale<T>(read: impl FnOnce(libc::locale_t) -> T) -> Option<T> {
    time_locale(|name| std::env::var(name).ok())?;
    // SAFETY : `newlocale` lit l'environnement sans toucher à la locale du
    // processus ; l'objet rendu n'est lu que par `read`, puis libéré.
    unsafe {
        let locale = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return None;
        }
        let value = read(locale);
        libc::freelocale(locale);
        Some(value)
    }
}

/// Lundi à défaut de locale.
pub(crate) fn first_day() -> Weekday {
    with_time_locale(|locale| {
        // SAFETY : `_NL_TIME_WEEK_1STDAY` rend un entier à la place du
        // pointeur ; `_NL_TIME_FIRST_WEEKDAY`, un pointeur vers un octet : le
        // rang.
        unsafe {
            let week_1stday = libc::nl_langinfo_l(NL_TIME_WEEK_1STDAY, locale) as usize as u32;
            let rank = libc::nl_langinfo_l(NL_TIME_FIRST_WEEKDAY, locale);
            let rank = if rank.is_null() {
                0
            } else {
                rank.cast::<u8>().read()
            };
            first_weekday(week_1stday, rank)
        }
    })
    .unwrap_or(Weekday::Monday)
}

/// Le cycle horaire de `T_FMT`, `None` à défaut de locale.
pub(crate) fn hours() -> Option<HourCycle> {
    let format = with_time_locale(|locale| {
        // SAFETY : `T_FMT` rend une chaîne C qui appartient à l'objet de
        // locale, copiée avant qu'il soit libéré.
        unsafe {
            let format = libc::nl_langinfo_l(libc::T_FMT, locale);
            (!format.is_null()).then(|| CStr::from_ptr(format).to_string_lossy().into_owned())
        }
    })??;
    hour_cycle(&format)
}
