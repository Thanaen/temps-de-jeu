//! Doublures et mesures pour les tests de ce crate et des autres (fonction
//! `testing`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use crate::registry::Registry;

/// Un export `.reg` de l'Éditeur du Registre, enregistré en UTF-8 : les
/// valeurs texte seulement. Comme le registre, il ignore la casse des noms.
#[derive(Debug, Default)]
pub struct RegFile {
    /// Par chemin en minuscules : le chemin tel qu'écrit, et ses valeurs
    /// (nom en minuscules, texte).
    keys: BTreeMap<String, (String, Vec<(String, String)>)>,
}

impl RegFile {
    pub fn parse(text: &str) -> RegFile {
        let mut file = RegFile::default();
        let mut current = None;
        for line in text.lines().map(str::trim) {
            if let Some(key) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let key = key.replacen("HKEY_LOCAL_MACHINE", "HKLM", 1).replacen(
                    "HKEY_CURRENT_USER",
                    "HKCU",
                    1,
                );
                let folded = key.to_lowercase();
                file.keys
                    .entry(folded.clone())
                    .or_insert_with(|| (key, Vec::new()));
                current = Some(folded);
            } else if let (Some(key), Some((name, value))) = (&current, line.split_once("\"=\"")) {
                let name = name.trim_start_matches('"').to_lowercase();
                let value = unescape(value.strip_suffix('"').unwrap_or(value));
                if let Some((_, values)) = file.keys.get_mut(key) {
                    values.push((name, value));
                }
            }
        }
        file
    }
}

/// `\\` et `\"` d'un texte `.reg`, lus en un seul passage.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => chars.next().unwrap_or('\\'),
            c => c,
        });
    }
    out
}

impl Registry for RegFile {
    fn subkeys(&self, key: &str) -> Vec<String> {
        let depth = key.split('\\').count();
        let prefix = format!("{}\\", key.to_lowercase());
        let names: BTreeMap<String, String> = self
            .keys
            .iter()
            .filter(|(folded, _)| folded.starts_with(&prefix))
            .filter_map(|(_, (path, _))| path.split('\\').nth(depth))
            .map(|name| (name.to_lowercase(), name.to_owned()))
            .collect();
        names.into_values().collect()
    }

    fn string(&self, key: &str, name: &str) -> Option<String> {
        let name = name.to_lowercase();
        self.keys
            .get(&key.to_lowercase())?
            .1
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    }
}

/// Un allocateur qui compte la mémoire allouée, pour mesurer le pic d'un
/// appel (banc et garde-fou de docs/perf/catalogues.md). Se déclare par
/// `#[global_allocator]`, dans un programme qui ne mesure qu'une chose à la
/// fois. Il ne compte que pendant [`CountingAllocator::peak_during`] : le
/// reste du temps, il ne coûte qu'une lecture de plus par allocation.
pub struct CountingAllocator;

static COUNTING: AtomicBool = AtomicBool::new(false);
/// Octets alloués depuis le début de la mesure en cours (libérer ce qui
/// l'était avant le fait descendre sous zéro, d'où le signe).
static ALLOCATED: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);

impl CountingAllocator {
    /// Ce que rend `f`, et le plus d'octets qu'il a eus alloués à la fois,
    /// en plus de ce qui l'était avant lui.
    /// Borne haute : un bloc agrandi compte l'ancienne et la nouvelle taille.
    pub fn peak_during<T>(f: impl FnOnce() -> T) -> (T, usize) {
        ALLOCATED.store(0, Ordering::Relaxed);
        PEAK.store(0, Ordering::Relaxed);
        COUNTING.store(true, Ordering::SeqCst);
        let value = f();
        COUNTING.store(false, Ordering::SeqCst);
        let peak = PEAK.load(Ordering::Relaxed).max(0);
        (value, usize::try_from(peak).unwrap_or(0))
    }

    fn add(bytes: usize) {
        if COUNTING.load(Ordering::Relaxed) {
            let bytes = isize::try_from(bytes).unwrap_or(isize::MAX);
            let now = ALLOCATED.fetch_add(bytes, Ordering::Relaxed) + bytes;
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
    }

    fn remove(bytes: usize) {
        if COUNTING.load(Ordering::Relaxed) {
            let bytes = isize::try_from(bytes).unwrap_or(isize::MAX);
            ALLOCATED.fetch_sub(bytes, Ordering::Relaxed);
        }
    }
}

// Un allocateur ne s'écrit pas sans `unsafe` ; celui-ci ne fait que compter.
// SAFETY: chaque méthode délègue à `System`, sous le même contrat.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: même contrat que `System::alloc`.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            CountingAllocator::add(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: même contrat que `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) };
        CountingAllocator::remove(layout.size());
    }

    // Celui de `System`, qui peut agrandir sur place, plutôt que celui par
    // défaut, qui copie toujours : le banc chronomètre sous cet allocateur.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: même contrat que `System::realloc`.
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            // Ancien et nouveau bloc comptés ensemble, comme quand il
            // déplace : le pic est une borne haute quand il agrandit sur
            // place.
            CountingAllocator::add(new_size);
            CountingAllocator::remove(layout.size());
        }
        new
    }
}
