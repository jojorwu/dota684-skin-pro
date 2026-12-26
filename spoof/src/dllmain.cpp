// spoof.dll — подмена инвентаря Dota 6.84 (x86).
//
// Загружается инжектором в dota.exe. Клиент и локальный сервер (боты) —
// в одном процессе, поэтому хуки ставятся и в client.dll, и в server.dll.
//
// Этап 3b: рабочий inline-хук (5-byte detour) на CDOTA_UnitInventory addItem
// (client.dll rva 0x556cd0, найден через Frida + Ghidra: виртуальная функция,
// 262 vtable-ссылок, использует item_rapier/item_refresher/item_cheese/
// dota_inventory_item_added). Хук дампит структуру инвентаря в spoof.log —
// это задел под подмену (этап 3c: инjectить предметы из spoof_items.json).
#include <windows.h>
#include <cstdio>
#include <cstdarg>
#include <cstring>
#include <string>
#include <thread>

static FILE* g_log = nullptr;

static void logf(const char* fmt, ...) {
    if (!g_log) return;
    va_list args;
    va_start(args, fmt);
    vfprintf(g_log, fmt, args);
    va_end(args);
    fflush(g_log);
}

static std::string read_config(const wchar_t* path) {
    FILE* f = nullptr;
    if (_wfopen_s(&f, path, L"rb") != 0 || !f) return std::string();
    std::string out;
    char buf[4096];
    size_t n;
    while ((n = fread(buf, 1, sizeof(buf), f)) > 0) out.append(buf, n);
    fclose(f);
    return out;
}

// ---------------------------------------------------------------------------
// Минимальный inline-хук: 5-byte jmp detour + trampoline.
struct Hook {
    void* target = nullptr;
    void* detour = nullptr;
    void* trampoline = nullptr;
    BYTE backup[5] = {0};
    bool active = false;
};

static bool install_hook(Hook* h, void* target, void* detour) {
    DWORD old = 0;
    if (!VirtualProtect(target, 5, PAGE_EXECUTE_READWRITE, &old)) return false;
    memcpy(h->backup, target, 5);
    // trampoline:orig 5 bytes + jmp back
    h->trampoline = VirtualAlloc(nullptr, 32, MEM_COMMIT, PAGE_EXECUTE_READWRITE);
    if (!h->trampoline) { VirtualProtect(target, 5, old, &old); return false; }
    memcpy(h->trampoline, target, 5);
    BYTE* t = (BYTE*)h->trampoline;
    t[0] = 0xE9;
    *(int*)(t + 1) = (int)((BYTE*)target + 5) - (int)(t + 5);
    // detour jmp at target
    BYTE* d = (BYTE*)target;
    d[0] = 0xE9;
    *(int*)(d + 1) = (int)detour - (int)(d + 5);
    VirtualProtect(target, 5, old, &old);
    FlushInstructionCache(GetCurrentProcess(), target, 5);
    h->target = target;
    h->detour = detour;
    h->active = true;
    return true;
}

// ---------------------------------------------------------------------------
// Дамп структуры инвентаря (thiscall: ecx=this, [esp+4]=arg1).
static void dump_inventory(void* p) {
    if (!p || !g_log) return;
    __try {
        char line[512];
        int n = 0;
        for (int i = 0; i < 64; i++) {
            DWORD v = *(DWORD*)((BYTE*)p + i * 4);
            n += _snprintf_s(line + n, sizeof(line) - n, _TRUNCATE, "%08x ", v);
        }
        logf("[spoof] addItem dump: %s\n", line);
        // строки по указателям
        for (int i = 0; i < 64; i++) {
            void* q = *(void**)((BYTE*)p + i * 4);
            if (!q) continue;
            __try {
                char s[128];
                if (IsBadReadPtr(q, 1)) continue;
                snprintf(s, sizeof(s), "%s", (const char*)q);
                bool printable = true;
                for (int k = 0; s[k]; k++)
                    if ((unsigned char)s[k] < 0x20) { printable = false; break; }
                if (printable && s[0]) logf("[spoof]   [%d] %s\n", i, s);
            } __except (EXCEPTION_EXECUTE_HANDLER) {}
        }
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        logf("[spoof] addItem dump fault\n");
    }
}

// Указатели для naked-кода (глобальные, абсолютный адрес в inline asm).
static void* dump_inventory_ptr = nullptr;
static void* g_addItem_trampoline = nullptr;

extern "C" __declspec(naked) void add_item_detour() {
    __asm {
        push eax
        push ecx
        push edx
        push ebx
        mov eax, [esp + 20]   // arg1 после 4 пушей + retaddr
        push eax
        call dword ptr [dump_inventory_ptr]
        add esp, 4
        pop ebx
        pop edx
        pop ecx
        pop eax
        jmp dword ptr [g_addItem_trampoline]
    }
}

BOOL WINAPI DllMain(HINSTANCE hinst, DWORD reason, LPVOID) {
    if (reason != DLL_PROCESS_ATTACH) return TRUE;
    DisableThreadLibraryCalls(hinst);

    wchar_t module_dir[MAX_PATH];
    GetModuleFileNameW(hinst, module_dir, MAX_PATH);
    *wcsrchr(module_dir, '\\') = 0;

    _wfopen_s(&g_log, (std::wstring(module_dir) + L"\\spoof.log").c_str(), L"ab");
    logf("[spoof] загружен в pid=%lu\n", GetCurrentProcessId());

    std::string cfg = read_config((std::wstring(module_dir) + L"\\spoof_items.json").c_str());
    logf("[spoof] spoof_items.json: %zu байт\n", cfg.size());

    // client.dll: addItem (CDOTA_UnitInventory::AddItem) rva 0x556cd0.
    // DLL может загрузиться раньше client.dll — ждём загрузки в фоне.
    std::thread([]{
        HMODULE hClient = nullptr;
        for (int i = 0; i < 240 && !hClient; i++) {
            hClient = GetModuleHandleA("client.dll");
            if (!hClient) Sleep(500);
        }
        static Hook g_hook;
        if (!hClient) {
            logf("[spoof] client.dll так и не появился — хук не поставлен\n");
            return;
        }
        dump_inventory_ptr = (void*)&dump_inventory;
        void* target = (BYTE*)hClient + 0x556cd0;
        if (install_hook(&g_hook, target, (void*)&add_item_detour)) {
            g_addItem_trampoline = g_hook.trampoline;
            logf("[spoof] hook client.dll+0x556cd0 (addItem) установлен\n");
        } else {
            logf("[spoof] ОШИБКА: не удалось поставить хук на addItem\n");
        }
    }).detach();
    logf("[spoof] готов\n");
    return TRUE;
}