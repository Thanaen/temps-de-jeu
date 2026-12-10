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

/// Lundi si la locale manque ou n'est pas installée, ou si c'est `C`.
pub(crate) fn first_day() -> Weekday {
    if time_locale(|name| std::env::var(name).ok()).is_none() {
        return Weekday::Monday;
    }
    // SAFETY : `newlocale` lit l'environnement sans toucher à la locale du
    // processus ; l'objet rendu n'est lu qu'ici puis libéré.
    // `_NL_TIME_WEEK_1STDAY` rend un entier à la place du pointeur ;
    // `_NL_TIME_FIRST_WEEKDAY`, un pointeur vers un octet : le rang.
    unsafe {
        let locale = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return Weekday::Monday;
        }
        let week_1stday = libc::nl_langinfo_l(NL_TIME_WEEK_1STDAY, locale) as usize as u32;
        let rank = libc::nl_langinfo_l(NL_TIME_FIRST_WEEKDAY, locale);
        let rank = if rank.is_null() {
            0
        } else {
            rank.cast::<u8>().read()
        };
        libc::freelocale(locale);
        first_weekday(week_1stday, rank)
    }
}

/// `None` si la locale manque ou n'est pas installée, ou si c'est `C`.
pub(crate) fn hours() -> Option<HourCycle> {
    time_locale(|name| std::env::var(name).ok())?;
    // SAFETY : comme ci-dessus ; `T_FMT` rend une chaîne C qui appartient à
    // l'objet de locale, copiée avant de le libérer.
    unsafe {
        let locale = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return None;
        }
        let format = libc::nl_langinfo_l(libc::T_FMT, locale);
        let format =
            (!format.is_null()).then(|| CStr::from_ptr(format).to_string_lossy().into_owned());
        libc::freelocale(locale);
        hour_cycle(&format?)
    }
}
