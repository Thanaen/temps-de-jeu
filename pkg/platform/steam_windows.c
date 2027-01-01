/* Les appels au client Steam (steam_windows.blood) : ses interfaces C++ s'appellent par le
 * rang de la méthode dans la table de l'objet, ce que seul un pointeur de fonction permet.
 * Les règles sont dans steam_windows.blood ; ici, rien que les appels.
 *
 * L'ordre des méthodes est figé par la version de l'interface. Une version que le client
 * ne connaît plus rend NULL. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

/* Un objet C++ : son premier champ est la table de ses méthodes. */
typedef void *const *const *object;
#define METHOD(self, rank, type) ((type)(*(self))[rank])

/* FriendGameInfo_t. */
typedef struct {
    uint64_t game;
    uint32_t ip;
    uint16_t port;
    uint16_t query_port;
    uint64_t lobby;
} game_info;

typedef struct {
    object client;
    object friends;
    int32_t pipe;
    int32_t user;
} session;

/* SteamClient021. */
typedef object (*create_interface)(const char *, int *);
typedef int32_t (*create_pipe)(object);
typedef bool (*release_pipe)(object, int32_t);
typedef int32_t (*connect_to_global_user)(object, int32_t);
typedef void (*release_user)(object, int32_t, int32_t);
typedef object (*get_friends)(object, int32_t, int32_t, const char *);

/* SteamFriends017. Un identifiant est rendu par une adresse que l'appelant fournit. */
typedef int32_t (*friend_count)(object, int32_t);
typedef uint64_t *(*friend_by_index)(object, uint64_t *, int32_t, int32_t);
typedef const char *(*friend_name)(object, uint64_t);
typedef bool (*friend_game)(object, uint64_t, game_info *);

void tdj_steam_close(session *s) {
    if (s->user) METHOD(s->client, 4, release_user)(s->client, s->pipe, s->user);
    if (s->pipe) METHOD(s->client, 1, release_pipe)(s->client, s->pipe);
    memset(s, 0, sizeof *s);
}

/* La bibliothèque n'est jamais déchargée. Elle cherche ses voisines dans son dossier. */
int32_t tdj_steam_open(const wchar_t *dll, session *s) {
    memset(s, 0, sizeof *s);
    HMODULE module = LoadLibraryExW(dll, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    create_interface create = module ? (create_interface)(void *)GetProcAddress(module, "CreateInterface") : NULL;
    s->client = create ? create("SteamClient021", NULL) : NULL;
    if (!s->client) return 0;
    s->pipe = METHOD(s->client, 0, create_pipe)(s->client);
    if (s->pipe) s->user = METHOD(s->client, 2, connect_to_global_user)(s->client, s->pipe);
    if (s->user) s->friends = METHOD(s->client, 8, get_friends)(s->client, s->user, s->pipe, "SteamFriends017");
    if (s->friends) return 1;
    tdj_steam_close(s);
    return 0;
}

int32_t tdj_steam_friend_count(const session *s, int32_t flags) {
    return METHOD(s->friends, 3, friend_count)(s->friends, flags);
}

uint64_t tdj_steam_friend_at(const session *s, int32_t index, int32_t flags) {
    uint64_t id = 0;
    METHOD(s->friends, 4, friend_by_index)(s->friends, &id, index, flags);
    return id;
}

/* Copie le nom et rend sa longueur, 0 si Steam n'en donne pas. */
uint32_t tdj_steam_friend_name(const session *s, uint64_t id, uint8_t *into, uint32_t size) {
    const char *name = METHOD(s->friends, 7, friend_name)(s->friends, id);
    if (!name) return 0;
    size_t length = strnlen(name, size);
    memcpy(into, name, length);
    return (uint32_t)length;
}

int32_t tdj_steam_friend_game(const session *s, uint64_t id, game_info *info) {
    return METHOD(s->friends, 8, friend_game)(s->friends, id, info);
}
