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
use std::marker::PhantomData;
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

/// Les méthodes de `SteamClient021` : leur rang dans sa table et leur
/// signature.
mod client {
    use super::*;

    pub const CREATE_PIPE: Method<unsafe extern "system" fn(Object) -> i32> =
        Method(0, PhantomData);
    pub const RELEASE_PIPE: Method<unsafe extern "system" fn(Object, i32) -> bool> =
        Method(1, PhantomData);
    pub const CONNECT_TO_GLOBAL_USER: Method<unsafe extern "system" fn(Object, i32) -> i32> =
        Method(2, PhantomData);
    pub const RELEASE_USER: Method<unsafe extern "system" fn(Object, i32, i32)> =
        Method(4, PhantomData);
    pub const GET_FRIENDS: Method<
        unsafe extern "system" fn(Object, i32, i32, *const c_char) -> Object,
    > = Method(8, PhantomData);
}

/// Les méthodes de `SteamFriends017`.
mod friends {
    use super::*;

    pub const COUNT: Method<unsafe extern "system" fn(Object, i32) -> i32> = Method(3, PhantomData);
    /// Un identifiant est rendu par une adresse, que l'appelant fournit.
    pub const BY_INDEX: Method<unsafe extern "system" fn(Object, *mut u64, i32, i32) -> *mut u64> =
        Method(4, PhantomData);
    pub const NAME: Method<unsafe extern "system" fn(Object, u64) -> *const c_char> =
        Method(7, PhantomData);
    pub const GAME_PLAYED: Method<unsafe extern "system" fn(Object, u64, *mut GameInfo) -> bool> =
        Method(8, PhantomData);
}

/// `k_EFriendFlagImmediate` : les amis, sans les demandes en attente.
const IMMEDIATE: i32 = 4;
/// Compte individuel de l'univers public : le numéro de compte s'y ajoute.
const INDIVIDUAL_ACCOUNT: u64 = 0x0110_0001_0000_0000;

/// Un objet C++ : son premier champ est la table de ses méthodes.
type Object = *mut *const *const c_void;

/// Une méthode : son rang dans la table, et `F`, son pointeur de fonction.
struct Method<F>(usize, PhantomData<F>);

impl<F: Copy> Method<F> {
    /// # Safety
    /// `object` doit être un objet vivant de l'interface de cette méthode.
    unsafe fn of(&self, object: Object) -> F {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY : l'objet est vivant, et sa table a cette méthode.
        unsafe { std::mem::transmute_copy(&*(*object).add(self.0)) }
    }
}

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
    // SAFETY : `dll` est la bibliothèque du client, et `with_friends` donne
    // une interface vivante.
    unsafe { with_friends(&dll, |friends| read_from(friends, me))? }
}

/// Se connecte au client Steam qui tourne, appelle `read` avec son interface
/// `SteamFriends017`, puis se déconnecte.
///
/// # Safety
/// `dll` doit être la bibliothèque du client Steam.
unsafe fn with_friends<T>(dll: &Path, read: impl FnOnce(Object) -> T) -> Option<T> {
    // SAFETY : la bibliothèque n'est jamais déchargée, et chaque interface
    // n'est utilisée qu'une fois obtenue.
    unsafe {
        let client = create_client(dll)?;
        let pipe = client::CREATE_PIPE.of(client)(client);
        if pipe == 0 {
            return None;
        }
        let user = client::CONNECT_TO_GLOBAL_USER.of(client)(client, pipe);
        let mut done = None;
        if user != 0 {
            let version = FRIENDS_VERSION.as_ptr();
            let friends = client::GET_FRIENDS.of(client)(client, user, pipe, version);
            if !friends.is_null() {
                done = Some(read(friends));
            }
            client::RELEASE_USER.of(client)(client, pipe, user);
        }
        client::RELEASE_PIPE.of(client)(client, pipe);
        done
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

/// Les amis du compte, qu'ils jouent ou non.
///
/// # Safety
/// `friends` doit être une interface `SteamFriends017` vivante.
unsafe fn ids(friends: Object) -> Vec<u64> {
    // SAFETY : voir le contrat de la fonction ; `id` est local.
    unsafe {
        let by_index = friends::BY_INDEX.of(friends);
        (0..friends::COUNT.of(friends)(friends, IMMEDIATE))
            .map(|index| {
                let mut id = 0;
                by_index(friends, &mut id, index, IMMEDIATE);
                id
            })
            .collect()
    }
}

/// Le nom d'un ami, vide si Steam n'en donne pas.
///
/// # Safety
/// `friends` doit être une interface `SteamFriends017` vivante.
unsafe fn name(friends: Object, id: u64) -> String {
    // SAFETY : voir le contrat de la fonction ; Steam rend un texte terminé
    // par zéro, copié aussitôt.
    unsafe {
        let name = friends::NAME.of(friends)(friends, id);
        if name.is_null() {
            return String::new();
        }
        CStr::from_ptr(name).to_string_lossy().into_owned()
    }
}

/// Le jeu Steam en cours d'un joueur, et où il s'y trouve.
///
/// # Safety
/// `friends` doit être une interface `SteamFriends017` vivante.
unsafe fn playing(friends: Object, id: u64) -> Option<(u32, Place)> {
    let mut info = GameInfo::default();
    // SAFETY : voir le contrat de la fonction ; `info` est local.
    let plays = unsafe { friends::GAME_PLAYED.of(friends)(friends, id, &mut info) };
    plays.then(|| Some((info.app()?, info.place()))).flatten()
}

/// # Safety
/// `friends` doit être une interface `SteamFriends017` vivante.
unsafe fn read_from(friends: Object, me: u64) -> Option<Reading> {
    // SAFETY : voir le contrat de la fonction.
    unsafe {
        let (app, mine) = playing(friends, me)?;
        let seen = ids(friends).into_iter().filter_map(|id| {
            let (_, theirs) = playing(friends, id).filter(|(theirs, _)| *theirs == app)?;
            Some(Friend {
                external_id: id.to_string(),
                name: name(friends, id),
                tie: Tie::between(&mine, &theirs)?,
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
        let friends = unsafe {
            with_friends(&dll, |friends| {
                let seen = |id| (id, name(friends, id), playing(friends, id).is_some());
                ids(friends).into_iter().map(seen).collect::<Vec<_>>()
            })
        }
        .expect("Steam ouvert");
        let count = friends.len();
        let valid = friends
            .iter()
            .filter(|(id, ..)| id >> 32 == INDIVIDUAL_ACCOUNT >> 32)
            .count();
        let named = friends
            .iter()
            .filter(|(_, name, _)| !name.is_empty())
            .count();
        let playing = friends.iter().filter(|(.., playing)| *playing).count();
        println!("{count} amis, {valid} identifiants valides, {named} noms, {playing} en jeu");
        assert!(count > 0);
        assert_eq!((valid, named), (count, count));
    }
}
