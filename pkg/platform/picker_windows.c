/* Le sélecteur de dossier ou de fichiers de Windows (picker.blood) : `IFileOpenDialog` ne
 * s'appelle que par sa table COM.
 *
 * À appeler d'un fil à part : la fenêtre de l'app continue de se dessiner derrière. */
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#include <windows.h>
#include <shobjidl.h>
#include <stdint.h>

enum { FAILED_TO_OPEN = -1, CLOSED = 0 };

/* Copie le chemin d'un élément à la suite, fini par un zéro ; rend sa longueur, zéro
 * compris, ou 0 s'il n'en a pas ou ne tient pas. */
static uint32_t copy_path(IShellItem *item, wchar_t *into, uint32_t size) {
    PWSTR path;
    if (FAILED(IShellItem_GetDisplayName(item, SIGDN_FILESYSPATH, &path))) return 0;
    uint32_t length = (uint32_t)lstrlenW(path) + 1;
    if (length > size) length = 0;
    for (uint32_t i = 0; i < length; i++) into[i] = path[i];
    CoTaskMemFree(path);
    return length;
}

static int32_t read_choice(IFileOpenDialog *dialog, wchar_t *into, uint32_t size) {
    IShellItemArray *items;
    if (FAILED(IFileOpenDialog_GetResults(dialog, &items))) return FAILED_TO_OPEN;
    uint32_t used = 0;
    DWORD count = 0;
    IShellItemArray_GetCount(items, &count);
    for (DWORD i = 0; i < count; i++) {
        IShellItem *item;
        if (FAILED(IShellItemArray_GetItemAt(items, i, &item))) continue;
        used += copy_path(item, into + used, size - used);
        IShellItem_Release(item);
    }
    IShellItemArray_Release(items);
    return (int32_t)used;
}

/* La fenêtre au premier plan si elle est à l'app : elle attend alors la fin du choix. */
static HWND own_window(void) {
    HWND window = GetForegroundWindow();
    DWORD process = 0;
    GetWindowThreadProcessId(window, &process);
    return process == GetCurrentProcessId() ? window : NULL;
}

static int32_t show(IFileOpenDialog *dialog, const wchar_t *accept, int32_t files, wchar_t *into, uint32_t size) {
    FILEOPENDIALOGOPTIONS options = 0;
    IFileOpenDialog_GetOptions(dialog, &options);
    options |= FOS_FORCEFILESYSTEM | (files ? FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST : FOS_PICKFOLDERS);
    if (FAILED(IFileOpenDialog_SetOptions(dialog, options))) return FAILED_TO_OPEN;
    IFileOpenDialog_SetOkButtonLabel(dialog, accept);
    HRESULT shown = IFileOpenDialog_Show(dialog, own_window());
    if (shown == HRESULT_FROM_WIN32(ERROR_CANCELLED)) return CLOSED;
    return FAILED(shown) ? FAILED_TO_OPEN : read_choice(dialog, into, size);
}

/* Rend la longueur des chemins écrits dans `into`, 0 si rien n'est choisi, -1 si le
 * sélecteur ne s'ouvre pas. */
int32_t tdj_pick(const wchar_t *accept, int32_t files, wchar_t *into, uint32_t size) {
    if (FAILED(CoInitializeEx(NULL, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE))) return FAILED_TO_OPEN;
    IFileOpenDialog *dialog;
    int32_t used = FAILED_TO_OPEN;
    if (SUCCEEDED(CoCreateInstance(&CLSID_FileOpenDialog, NULL, CLSCTX_INPROC_SERVER, &IID_IFileOpenDialog, (void **)&dialog))) {
        used = show(dialog, accept, files, into, size);
        IFileOpenDialog_Release(dialog);
    }
    CoUninitialize();
    return used;
}
