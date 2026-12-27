//! Les amis vus dans la partie en cours, demandés au client Steam qui tourne
//! (specs/002-amis-de-jeu/research.md).
//!
//! `steamclient64.dll`, livrée avec Steam, donne ses interfaces par leur nom
//! et leur version ; l'ordre de leurs méthodes est figé par cette version.
//! Une version que le client ne connaît plus rend NULL, et il n'y a pas de
//! relevé. Aucun identifiant de jeu n'est annoncé : pour Steam, rien n'est
//! lancé. Rien n'est écrit, et le jeu n'est pas touché.
//!
//! Appelé dans un processus à part, d'un seul relevé : la DLL ne reste pas
//! chargée dans l'agent, où elle gênerait la mise à jour de Steam et où un
//! plantage couperait le suivi.

use std::ffi::{CStr, c_char, c_void};
use std::mem::transmute;
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use tdj_core::friends::{Friend, Place, Reading, Tie};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use winreg::HKCU;

const CLIENT_VERSION: &CStr = c"SteamClient021";
const FRIENDS_VERSION: &CStr = c"SteamFriends017";

/// Rang des méthodes dans la table de `SteamClient021`.
mod client {
    pub const CREATE_PIPE: usize = 0;
    pub const RELEASE_PIPE: usize = 1;
    pub const CONNECT_TO_GLOBAL_USER: usize = 2;
    pub const RELEASE_USER: usize = 4;
    pub const GET_FRIENDS: usize = 8;
}

/// Rang des méthodes dans la table de `SteamFriends017`.
mod friends {
    pub const COUNT: usize = 3;
    pub const BY_INDEX: usize = 4;
    pub const NAME: usize = 7;
    pub const GAME_PLAYED: usize = 8;
}

/// `k_EFriendFlagImmediate` : les amis, sans les demandes en attente.
const IMMEDIATE: i32 = 4;
/// Compte individuel de l'univers public : le numéro de compte s'y ajoute.
const INDIVIDUAL_ACCOUNT: u64 = 0x0110_0001_0000_0000;

/// Un objet C++ : son premier champ est la table de ses méthodes.
type Object = *mut *const *const c_void;

/// `FriendGameInfo_t`.
#[repr(C)]
#[derive(Default)]
struct GameInfo {
    game: u64,
    ip: u32,
    port: u16,
    query_port: u16,
    lobby: u64,
}

const _: () = assert!(size_of::<GameInfo>() == 24);

impl GameInfo {
    /// L'identifiant Steam du jeu, ou `None` pour un raccourci ou un mod.
    fn app(&self) -> Option<u32> {
        u32::try_from(self.game)
            .ok()
            .filter(|app| *app != 0 && app >> 24 == 0)
    }

    fn place(&self) -> Place {
        Place {
            lobby: (self.lobby != 0).then_some(self.lobby),
            server: (self.ip != 0).then_some((self.ip, self.port)),
        }
    }
}

/// Le relevé du moment. `None` : Steam fermé, déconnecté ou d'une version
/// inconnue, ou aucun jeu Steam en cours.
pub fn read_friends() -> Option<Reading> {
    let (dll, me) = running_client()?;
    // SAFETY : `dll` est la bibliothèque du client Steam de l'utilisateur,
    // jamais déchargée ; chaque méthode est appelée avec la signature que
    // sa version d'interface fixe.
    unsafe {
        let client = create_client(&dll)?;
        let pipe =
            method::<unsafe extern "system" fn(Object) -> i32>(client, client::CREATE_PIPE)(client);
        if pipe == 0 {
            return None;
        }
        let user = method::<unsafe extern "system" fn(Object, i32) -> i32>(
            client,
            client::CONNECT_TO_GLOBAL_USER,
        )(client, pipe);
        let reading = (user != 0)
            .then(|| {
                method::<unsafe extern "system" fn(Object, i32, i32, *const c_char) -> Object>(
                    client,
                    client::GET_FRIENDS,
                )(client, user, pipe, FRIENDS_VERSION.as_ptr())
            })
            .filter(|friends| !friends.is_null())
            .and_then(|friends| read_from(friends, me));
        if user != 0 {
            method::<unsafe extern "system" fn(Object, i32, i32)>(client, client::RELEASE_USER)(
                client, pipe, user,
            );
        }
        method::<unsafe extern "system" fn(Object, i32) -> bool>(client, client::RELEASE_PIPE)(
            client, pipe,
        );
        reading
    }
}

/// La bibliothèque du client qui tourne et l'identifiant du compte connecté.
fn running_client() -> Option<(PathBuf, u64)> {
    let active = HKCU
        .open_subkey(r"Software\Valve\Steam\ActiveProcess")
        .ok()?;
    let account: u32 = active.get_value("ActiveUser").ok()?;
    let dll: String = active.get_value("SteamClientDll64").ok()?;
    let dll = PathBuf::from(dll);
    (account != 0 && dll.is_absolute()).then_some((dll, INDIVIDUAL_ACCOUNT + u64::from(account)))
}

/// # Safety
/// `dll` doit être la bibliothèque du client Steam.
unsafe fn create_client(dll: &Path) -> Option<Object> {
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY : chemin absolu terminé par zéro ; la DLL cherche ses voisines
    // dans son propre dossier.
    let module =
        unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return None;
    }
    // SAFETY : module chargé, nom terminé par zéro.
    let create = unsafe { GetProcAddress(module, c"CreateInterface".as_ptr().cast()) }?;
    // SAFETY : signature publique de `CreateInterface`.
    let create: unsafe extern "system" fn(*const c_char, *const i32) -> Object =
        unsafe { transmute(create) };
    // SAFETY : version terminée par zéro ; le code de retour est facultatif.
    let client = unsafe { create(CLIENT_VERSION.as_ptr(), null()) };
    (!client.is_null()).then_some(client)
}

/// La méthode de rang `index` de `object`.
///
/// # Safety
/// `F` doit être le pointeur de fonction de cette méthode.
unsafe fn method<F: Copy>(object: Object, index: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
    // SAFETY : `object` est un objet C++ vivant, sa table a cette méthode.
    unsafe { std::mem::transmute_copy(&*(*object).add(index)) }
}

/// # Safety
/// `friends` doit être une interface `SteamFriends017` vivante.
unsafe fn read_from(friends: Object, me: u64) -> Option<Reading> {
    type Count = unsafe extern "system" fn(Object, i32) -> i32;
    // Un identifiant est rendu par une adresse, que l'appelant fournit.
    type ByIndex = unsafe extern "system" fn(Object, *mut u64, i32, i32) -> *mut u64;
    type Name = unsafe extern "system" fn(Object, u64) -> *const c_char;
    type GamePlayed = unsafe extern "system" fn(Object, u64, *mut GameInfo) -> bool;
    // SAFETY : voir le contrat de la fonction ; les structures sont locales.
    unsafe {
        let game_played = method::<GamePlayed>(friends, friends::GAME_PLAYED);
        let playing = |id: u64| {
            let mut info = GameInfo::default();
            game_played(friends, id, &mut info)
                .then(|| Some((info.app()?, info.place())))
                .flatten()
        };
        let (app, mine) = playing(me)?;
        let count = method::<Count>(friends, friends::COUNT)(friends, IMMEDIATE);
        let by_index = method::<ByIndex>(friends, friends::BY_INDEX);
        let name = method::<Name>(friends, friends::NAME);
        let seen = (0..count).filter_map(|index| {
            let mut id = 0;
            by_index(friends, &mut id, index, IMMEDIATE);
            let (_, theirs) = playing(id).filter(|(theirs, _)| *theirs == app)?;
            let tie = Tie::between(&mine, &theirs)?;
            let name = name(friends, id);
            let name = if name.is_null() {
                String::new()
            } else {
                CStr::from_ptr(name).to_string_lossy().into_owned()
            };
            Some(Friend {
                external_id: id.to_string(),
                name,
                tie,
            })
        });
        Some(Reading {
            app,
            placed: mine.is_known(),
            friends: seen.collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_steam_app_has_an_id() {
        let app = |game| {
            GameInfo {
                game,
                ..GameInfo::default()
            }
            .app()
        };
        assert_eq!(app(1_867_240), Some(1_867_240));
        assert_eq!(app(0), None);
        // Raccourci ajouté à la main : le genre est au-dessus du numéro.
        assert_eq!(app(0x8000_0000_0200_0000), None);
    }

    /// Contre le vrai client : compte les amis et vérifie leurs
    /// identifiants, sans rien écrire d'eux. À lancer Steam ouvert, avec
    /// `--ignored`.
    #[test]
    #[ignore = "demande un client Steam connecté"]
    fn the_running_client_lists_friends() {
        let (dll, _) = running_client().expect("Steam connecté");
        // SAFETY : comme `read_friends`.
        let (count, valid, named, playing) = unsafe {
            let client = create_client(&dll).unwrap();
            let pipe = method::<unsafe extern "system" fn(Object) -> i32>(
                client,
                client::CREATE_PIPE,
            )(client);
            let user = method::<unsafe extern "system" fn(Object, i32) -> i32>(
                client,
                client::CONNECT_TO_GLOBAL_USER,
            )(client, pipe);
            let list = method::<unsafe extern "system" fn(Object, i32, i32, *const c_char) -> Object>(
                client,
                client::GET_FRIENDS,
            )(client, user, pipe, FRIENDS_VERSION.as_ptr());
            let count = method::<unsafe extern "system" fn(Object, i32) -> i32>(
                list,
                friends::COUNT,
            )(list, IMMEDIATE);
            let (mut valid, mut named, mut playing) = (0, 0, 0);
            for index in 0..count {
                let mut id = 0u64;
                method::<unsafe extern "system" fn(Object, *mut u64, i32, i32) -> *mut u64>(
                    list,
                    friends::BY_INDEX,
                )(list, &mut id, index, IMMEDIATE);
                valid += i32::from(id >> 32 == INDIVIDUAL_ACCOUNT >> 32);
                let name = method::<unsafe extern "system" fn(Object, u64) -> *const c_char>(
                    list,
                    friends::NAME,
                )(list, id);
                named += i32::from(!CStr::from_ptr(name).is_empty());
                let mut info = GameInfo::default();
                method::<unsafe extern "system" fn(Object, u64, *mut GameInfo) -> bool>(
                    list,
                    friends::GAME_PLAYED,
                )(list, id, &mut info);
                playing += i32::from(info.app().is_some());
            }
            method::<unsafe extern "system" fn(Object, i32, i32)>(client, client::RELEASE_USER)(
                client, pipe, user,
            );
            method::<unsafe extern "system" fn(Object, i32) -> bool>(client, client::RELEASE_PIPE)(
                client, pipe,
            );
            (count, valid, named, playing)
        };
        println!("{count} amis, {valid} identifiants valides, {named} noms, {playing} en jeu");
        assert!(count > 0);
        assert_eq!((valid, named), (count, count));
    }
}
