// Prototype: keeps a Godot game's scripts inside the game's own folders by
// checking the calls the engine makes to Windows. Not part of the app.
//
// The engine is one .exe, and scripts have no way to reach Windows except
// through it. Every such call goes through the .exe's import table, so
// replacing entries there covers every script route to it, however indirect.
// DLLs have their own import tables and are not affected.
//
// Settings, read once at start: DMM_GUARD=block (default), log or off.
// DMM_GUARD_LOG is the log file, DMM_GUARD_APP
// the name of the game's save folder, and DMM_ASK the event that asks a program
// outside the game to open the mods folder. What isn't about files is in doors.h.
#include <winsock2.h>
#include <windows.h>
#include <shellapi.h>
#include <ws2tcpip.h>
#include <cstdarg>
#include <cstdio>
#include <cstdint>
#include <string>
#include <vector>
#include <algorithm>
#include <functional>
#include <atomic>
using std::wstring;

static bool g_block = true;
static wstring g_game, g_user, g_windows, g_exe, g_logfile, g_appdata, g_ask, g_env;
static CRITICAL_SECTION g_lock;

static wstring lower(wstring s) { if (!s.empty()) CharLowerBuffW(&s[0], (DWORD)s.size()); return s; }
static bool starts(const wstring &s, const wstring &p) { return s.compare(0, p.size(), p) == 0; }
static bool ends(const wstring &s, const wstring &p) { return s.size() >= p.size() && s.compare(s.size() - p.size(), p.size(), p) == 0; }
static bool inside(const wstring &p, const wstring &root) { return p == root || starts(p, root + L"\\"); }

// Returns true if the call must be refused.
static bool refuse(const char *call, const wstring &what) {
	EnterCriticalSection(&g_lock);
	HANDLE h = CreateFileW(g_logfile.c_str(), FILE_APPEND_DATA, FILE_SHARE_READ, nullptr, OPEN_ALWAYS, 0, nullptr);
	if (h != INVALID_HANDLE_VALUE) {
		std::string line = std::string(*call == '(' || !strncmp(call, "NOTE", 4) ? "" : g_block ? "blocked " : "would block ") + call + " ";
		char buf[2048]; int n = WideCharToMultiByte(CP_UTF8, 0, what.c_str(), (int)what.size(), buf, sizeof buf, nullptr, nullptr);
		line.append(buf, n > 0 ? n : 0).append("\r\n");
		DWORD w; WriteFile(h, line.data(), (DWORD)line.size(), &w, nullptr); CloseHandle(h);
	}
	LeaveCriticalSection(&g_lock);
	return g_block;
}

// What looking at paths costs the game, for the report.
static std::atomic<uint64_t> g_paths{ 0 }, g_path_ticks{ 0 };
struct Timed {
	LARGE_INTEGER from;
	Timed() { QueryPerformanceCounter(&from); }
	~Timed() { LARGE_INTEGER to; QueryPerformanceCounter(&to); g_paths++; g_path_ticks += (uint64_t)(to.QuadPart - from.QuadPart); }
};
// Full path in lower case with links and short names followed, or "" if it is
// not an ordinary path on a drive.
static wstring real_path(const wchar_t *in) {
	Timed timed;
	if (!in || !*in) return L"";
	wstring p = in;
	std::replace(p.begin(), p.end(), L'/', L'\\');
	if (starts(p, L"\\\\?\\") && p.size() > 6 && p[5] == L':') p = p.substr(4);
	if (starts(p, L"\\\\")) return L""; // shares, devices, pipes
	wchar_t full[32768];
	DWORD n = GetFullPathNameW(p.c_str(), 32768, full, nullptr);
	if (!n || n >= 32768) return L"";
	p = full;
	if (p.size() < 3 || p[1] != L':' || p.find(L':', 2) != wstring::npos) return L""; // also alternate streams
	wstring rest;
	while (true) {
		HANDLE h = CreateFileW(p.c_str(), 0, 7, nullptr, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, nullptr);
		if (h != INVALID_HANDLE_VALUE) {
			wchar_t fin[32768]; n = GetFinalPathNameByHandleW(h, fin, 32768, 0); CloseHandle(h);
			if (!n || n >= 32768) return L"";
			p = fin;
			if (starts(p, L"\\\\?\\")) p = p.substr(4);
			if (p.size() < 2 || p[1] != L':') return L"";
			break;
		}
		size_t cut = p.find_last_of(L'\\');
		if (cut == wstring::npos || cut < 2) break;
		rest = p.substr(cut) + rest; p = p.substr(0, cut == 2 ? 3 : cut);
		if (cut == 2) break;
	}
	while (!p.empty() && p.back() == L'\\') p.pop_back();
	p += rest;
	while (p.size() > 2 && p.back() == L'\\') p.pop_back();
	return lower(p);
}

// Single things outside the game's folders that Defilade or its engine reads.
static bool known_read(const wstring &p) {
	return p == g_appdata + L"\\wtablet\\wacom_tablet.dat" // the engine: pen settings
		|| inside(p, g_appdata + L"\\godot\\app_userdata\\ai cover system"); // Defilade looks for this at start, probably saves under an older name
}
// How Defilade tells which Linux it is on under Proton, where Z: is the whole disk.
// Compared as written, because the file is often a link.
static bool is_os_release(const wchar_t *in) {
	wstring s = lower(in ? in : L"");
	std::replace(s.begin(), s.end(), L'/', L'\\');
	if (starts(s, L"\\\\?\\")) s = s.substr(4);
	return s == L"z:\\etc\\os-release";
}
static bool may_read(const wstring &p) {
	// Looking at a drive or a parent folder of the game is needed to walk to it; its listing is refused elsewhere.
	return !p.empty() && (inside(p, g_game) || inside(p, g_user) || inside(p, g_windows) || known_read(p));
}
static bool may_stat(const wstring &p) { return may_read(p) || (!p.empty() && (starts(g_game, p) || starts(g_user, p))); }

static bool runs_later(const wstring &p) { // files that would run, or change what runs, next time
	static const wchar_t *ext[] = { L".exe", L".dll", L".com", L".scr", L".bat", L".cmd", L".ps1", L".vbs", L".js", L".lnk", L".url", L".msi",
		L".gd", L".gdc", L".gdextension", L".pck", L".so", L".dylib" };
	for (auto e : ext) if (ends(p, e)) return true;
	wstring name = p.substr(p.find_last_of(L'\\') + 1);
	return name == L"mod.json" || name == L"override.cfg" || starts(name, L"dmm-");
}
static bool may_write(const wstring &p) {
	if (p.empty() || runs_later(p)) return false;
	// DefiladeSE reads two mods folders. In both, only inside a mod's own folder, and nothing
	// that can carry scripts along.
	for (auto &root : { g_game + L"\\mods", g_user + L"\\mods" }) {
		if (!inside(p, root)) continue;
		for (auto e : { L".zip", L".tscn", L".scn", L".tres", L".res" }) if (ends(p, e)) return false;
		return p.size() > root.size() && p.find(L'\\', root.size() + 1) != wstring::npos;
	}
	return inside(p, g_user) && p != g_user;
}
// Whether everything in a folder could also be written one by one where it is going.
static bool may_carry(const wstring &from, const wstring &to, int &left, int deep = 0) {
	WIN32_FIND_DATAW d;
	HANDLE h = FindFirstFileW((from + L"\\*").c_str(), &d);
	if (h == INVALID_HANDLE_VALUE) return false;
	bool ok = deep < 32;
	do {
		wstring name = lower(d.cFileName);
		if (name == L"." || name == L"..") continue;
		bool folder = d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY;
		if (--left < 0 || (d.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) || !may_write(to + L"\\" + name)) ok = false;
		else if (folder) ok = may_carry(from + L"\\" + name, to + L"\\" + name, left, deep + 1);
	} while (ok && FindNextFileW(h, &d));
	FindClose(h);
	return ok;
}
#define DENY(name, path, ret) do { if (refuse(name, path)) { SetLastError(ERROR_ACCESS_DENIED); return ret; } } while (0)
static bool bad_read(const wchar_t *p) { return !may_read(real_path(p)) && !is_os_release(p); }
static bool bad_stat(const wchar_t *p) { return !may_stat(real_path(p)) && !is_os_release(p); }
static bool bad_write(const wchar_t *p) { return !may_write(real_path(p)); }
static bool device_ok(const wchar_t *p) { // controllers and the console
	wstring s = lower(p ? p : L"");
	return starts(s, L"\\\\?\\hid#") || starts(s, L"\\\\?\\usb#") || s == L"nul" || s == L"conin$" || s == L"conout$";
}

static wstring widen(const char *s) { wchar_t b[32768]; b[0] = 0; if (s) MultiByteToWideChar(CP_ACP, 0, s, -1, b, 32768); return b; }
#include "doors.h"
#include "steam.h"

// --- programs -------------------------------------------------------------
// Defilade reads two things from the registry with reg.exe: whether it runs under
// Wine, and how much memory the graphics card has. Only these exact queries pass.
static const wchar_t *known_query(int n, LPWSTR *av) {
	static wchar_t key[128];
	if (n != 3 || real_path(av[0]) != g_windows + L"\\system32\\reg.exe" || lower(av[1]) != L"query") return nullptr;
	wstring k = lower(av[2]), cards = L"hklm\\system\\currentcontrolset\\control\\class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
	if (k != L"hklm\\software\\wine" && k != L"hkcu\\software\\wine" && k != cards) {
		if (!starts(k, cards + L"\\") || k.size() != cards.size() + 5) return nullptr;
		for (size_t i = cards.size() + 1; i < k.size(); i++) if (k[i] < L'0' || k[i] > L'9') return nullptr;
	}
	return wcscpy(key, k.c_str());
}
static BOOL WINAPI h_CreateProcessW(LPCWSTR app, LPWSTR cmd, LPSECURITY_ATTRIBUTES a, LPSECURITY_ATTRIBUTES b, BOOL inh, DWORD fl, LPVOID env, LPCWSTR dir, LPSTARTUPINFOW si, LPPROCESS_INFORMATION pi) {
	// The game starts copies of itself for battles. Those are fine unless told to load something else.
	int n = 0; bool ok = false;
	LPWSTR *av = cmd ? CommandLineToArgvW(cmd, &n) : nullptr;
	if (!app && av && n > 0 && real_path(av[0]) == g_exe) {
		ok = true;
		for (int i = 1; i < n; i++) {
			wstring s = lower(av[i]);
			if (s == L"--" || s == L"++") break; // the rest is for the game's own scripts
			for (auto bad : { L"--main-pack", L"--path", L"--script", L"-s", L"--scene", L"--upwards", L"--write-movie", L"--log-file", L"--remote-debug" })
				if (s == bad) ok = false;
			if (s.size() > 4 && (ends(s, L".pck") || ends(s, L".tscn") || ends(s, L".scn") || ends(s, L".godot"))) ok = false;
		}
	}
	if (!app && av && n > 0) {
		EnterCriticalSection(&g_lock);
		const wchar_t *k = known_query(n, av);
		wstring line = k ? L"\"" + g_windows + L"\\system32\\reg.exe\" query \"" + k + L"\"" : L"";
		LeaveCriticalSection(&g_lock);
		if (k) { // written out again here, with the settings the game started with, so nothing else comes along
			LocalFree(av);
			return CreateProcessW((g_windows + L"\\system32\\reg.exe").c_str(), &line[0], a, b, inh, fl | CREATE_UNICODE_ENVIRONMENT, &g_env[0], g_windows.c_str(), si, pi);
		}
	}
	if (av) LocalFree(av);
	if (!ok) DENY("start program", cmd ? cmd : L"?", FALSE);
	return CreateProcessW(app, cmd, a, b, inh, fl, env, dir, si, pi);
}
// Opening a folder from in here would let a mod choose what Explorer shows, and a
// prepared folder can act on being shown. So the mods folder is only asked for: the
// request is an event with no data, and a program outside the game checks the folder
// and opens it. Any other folder is refused.
static HINSTANCE WINAPI h_ShellExecuteW(HWND w, LPCWSTR op, LPCWSTR file, LPCWSTR args, LPCWSTR dir, INT show) {
	wstring f = lower(file ? file : L"");
	if ((starts(f, L"https://") || starts(f, L"http://") || starts(f, L"steam://")) && !args) {
		if (!link_opens(file)) return (HINSTANCE)42; // the program outside asks and opens it
	} else {
		wstring p = real_path(f == L"explorer.exe" ? args : file);
		if (!g_ask.empty() && inside(p, g_game + L"\\mods")) {
			HANDLE e = OpenEventW(EVENT_MODIFY_STATE, FALSE, g_ask.c_str());
			bool asked = e && SetEvent(e);
			if (e) CloseHandle(e);
			if (asked) return (HINSTANCE)42; // above 32 means it worked
		}
		DENY("open", f + (args ? L" " + wstring(args) : L""), (HINSTANCE)5);
	}
	return ShellExecuteW(w, op, file, args, dir, show);
}
// Copies of the game inherit these, so changing one could switch the guard off in a
// copy, move its save folder, or make the graphics driver load a DLL.
static bool known_variable(const wstring &name, const wchar_t *value) {
	if (name == L"disable_layer_amd_switchable_graphics_1") return true; // the engine: only switches off a faulty graphics add-on
	if (!value) return !GetEnvironmentVariableW(name.c_str(), nullptr, 0); // removing one that isn't set
	// GodotSteam, when it connects to Steam: Defilade's own number.
	if (name == L"steamappid" || name == L"steamgameid") return wcscmp(value, L"5246700") == 0;
	// The game's Sentry part: where its own DLL is. Scripts can't put a DLL there.
	// It is renamed to libsentry_orig.dll when a loader takes its place.
	if (name != L"sentry_godot_lib_path") return false;
	wstring p = real_path(value);
	return p == g_game + L"\\libsentry.windows.release.x86_64.dll" || p == g_game + L"\\libsentry_orig.dll";
}
static BOOL WINAPI h_SetEnvironmentVariableW(LPCWSTR n, LPCWSTR v) {
	if (!known_variable(lower(n ? n : L""), v)) DENY("set variable", wstring(n ? n : L"") + L"=" + (v ? v : L""), FALSE);
	return SetEnvironmentVariableW(n, v);
}
static HANDLE WINAPI h_OpenProcess(DWORD acc, BOOL inh, DWORD pid) {
	if (acc & (PROCESS_TERMINATE | PROCESS_VM_WRITE | PROCESS_CREATE_THREAD)) {
		HANDLE q = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
		wchar_t b[32768]; DWORD n = 32768; bool own = q && QueryFullProcessImageNameW(q, 0, b, &n) && real_path(b) == g_exe;
		if (q) CloseHandle(q);
		if (!own) DENY("stop program", std::to_wstring(pid), nullptr);
	}
	return OpenProcess(acc, inh, pid);
}

// --- native libraries -----------------------------------------------------
// The game's own way to Steam, right beside its program, where the guard lets no mod write.
// If the engine opens it after us, refusing it would take every match away.
static bool is_steam_library(const wstring &p) {
	if (p.size() <= g_game.size() || p.substr(0, p.find_last_of(L'\\')) != g_game) return false;
	wstring f = p.substr(g_game.size() + 1);
	return f == L"steam_api64.dll" || (starts(f, L"libgodotsteam.") && f.size() > 4 && !f.compare(f.size() - 4, 4, L".dll"));
}
static bool bad_library(const wchar_t *name) {
	if (!name) return true;
	wstring p = real_path(name);
	return !inside(p, g_windows) && !is_steam_library(p);
}
static HMODULE WINAPI h_LoadLibraryExW(LPCWSTR n, HANDLE h, DWORD f) {
	// A bare name, such as the pen driver the engine tries, means one already loaded or one
	// Windows has. Nothing else is searched, so one that isn't there just isn't found.
	if (n && *n && !wcspbrk(n, L"\\/:")) {
		if (HMODULE m = GetModuleHandleW(n)) return m;
		HMODULE m = LoadLibraryExW(n, nullptr, (f & ~(DWORD)LOAD_WITH_ALTERED_SEARCH_PATH) | LOAD_LIBRARY_SEARCH_SYSTEM32);
		if (m || g_block) return m;
		// Only watching changes nothing, so it's searched for as usual.
		if ((m = LoadLibraryExW(n, h, f))) refuse("load library", n);
		return m;
	}
	if (bad_library(n)) {
		// A mod's own program code. Once loaded it can do anything, so this is one big question.
		wstring p = real_path(n);
		string what = inside(p, g_game + L"\\mods") ? utf8(p.substr(g_game.size() + 6)) : "";
		bool yes = !what.empty() && ask_now("code", what) == Answer::yes && g_doors == Doors::ask;
		if (!yes) DENY("load library", n ? n : L"", nullptr);
	}
	return LoadLibraryExW(n, h, f);
}
static HMODULE WINAPI h_LoadLibraryW(LPCWSTR n) { return h_LoadLibraryExW(n, nullptr, 0); }
static HMODULE WINAPI h_LoadLibraryA(LPCSTR n) { wchar_t b[1024]; b[0] = 0; if (n) MultiByteToWideChar(CP_ACP, 0, n, -1, b, 1024); return h_LoadLibraryExW(n ? b : nullptr, nullptr, 0); }

// --- files ----------------------------------------------------------------
static HANDLE WINAPI h_CreateFileW(LPCWSTR p, DWORD acc, DWORD sh, LPSECURITY_ATTRIBUTES sa, DWORD disp, DWORD fl, HANDLE t) {
	if (!device_ok(p)) {
		bool wr = (acc & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_ATTRIBUTES | DELETE | WRITE_DAC | WRITE_OWNER)) || (disp != OPEN_EXISTING) || (fl & FILE_FLAG_DELETE_ON_CLOSE);
		wstring r = real_path(p);
		if (wr ? !may_write(r) : (acc & ~(FILE_READ_ATTRIBUTES | SYNCHRONIZE)) ? bad_read(p) : bad_stat(p)) DENY(wr ? "write file" : "read file", p ? p : L"", INVALID_HANDLE_VALUE);
	}
	return CreateFileW(p, acc, sh, sa, disp, fl, t);
}
static HANDLE WINAPI h_CreateFileA(LPCSTR p, DWORD acc, DWORD sh, LPSECURITY_ATTRIBUTES sa, DWORD disp, DWORD fl, HANDLE t) {
	wchar_t b[32768]; b[0] = 0; MultiByteToWideChar(CP_ACP, 0, p, -1, b, 32768); return h_CreateFileW(b, acc, sh, sa, disp, fl, t);
}
// The guard and the game can be built with different C libraries (the official
// Godot uses msvcrt, Defilade uses ucrt), and a file opened by one crashes the
// other. So these use whichever one the game imports.
static decltype(&_wfsopen) was_wfsopen;
static decltype(&_wfopen) was_wfopen;
static decltype(&remove) was_remove;
static int *(*was_errno)();
static void set_errno(int e) { if (was_errno) *was_errno() = e; }
static bool bad_open(const wchar_t *p, const wchar_t *mode) {
	if (device_ok(p)) return false;
	bool wr = !mode || wcspbrk(mode, L"wa+WA");
	return (wr ? bad_write(p) : bad_read(p)) && refuse(wr ? "write file" : "read file", p ? p : L"");
}
static FILE *h_wfsopen(const wchar_t *p, const wchar_t *m, int s) { if (bad_open(p, m)) { set_errno(EACCES); return nullptr; } return was_wfsopen(p, m, s); }
static FILE *h_wfopen(const wchar_t *p, const wchar_t *m) { if (bad_open(p, m)) { set_errno(EACCES); return nullptr; } return was_wfopen(p, m); }
static errno_t h_wfopen_s(FILE **f, const wchar_t *p, const wchar_t *m) { if (bad_open(p, m)) { if (f) *f = nullptr; return EACCES; } *f = was_wfopen(p, m); return *f ? 0 : was_errno ? *was_errno() : ENOENT; }
static FILE *h_fopen(const char *p, const char *m) { return h_wfopen(widen(p).c_str(), widen(m).c_str()); }
static int h_remove(const char *p) { if (bad_write(widen(p).c_str()) && refuse("delete file", widen(p))) { set_errno(EACCES); return -1; } return was_remove(p); }
static BOOL WINAPI h_DeleteFileW(LPCWSTR p) { if (bad_write(p)) DENY("delete file", p, FALSE); return DeleteFileW(p); }
static BOOL WINAPI h_RemoveDirectoryW(LPCWSTR p) { if (bad_write(p)) DENY("delete folder", p, FALSE); return RemoveDirectoryW(p); }
static BOOL WINAPI h_CreateDirectoryW(LPCWSTR p, LPSECURITY_ATTRIBUTES a) { wstring r = real_path(p); if (!may_write(r) && !may_stat(r)) DENY("make folder", p, FALSE); return CreateDirectoryW(p, a); }
static bool bad_move(const wchar_t *a, const wchar_t *b) {
	if (bad_write(a) || bad_write(b)) return true;
	DWORD what = GetFileAttributesW(a);
	int left = 5000;
	return what != INVALID_FILE_ATTRIBUTES && (what & FILE_ATTRIBUTE_DIRECTORY) && !may_carry(real_path(a), real_path(b), left);
}
static BOOL WINAPI h_MoveFileW(LPCWSTR a, LPCWSTR b) { if (bad_move(a, b)) DENY("move file", wstring(a) + L" -> " + b, FALSE); return MoveFileW(a, b); }
static BOOL WINAPI h_MoveFileExA(LPCSTR a, LPCSTR b, DWORD f) { wstring x = widen(a), y = widen(b); if (!b || bad_move(x.c_str(), y.c_str())) DENY("move file", x + L" -> " + y, FALSE); return MoveFileExA(a, b, f); }
static BOOL WINAPI h_ReplaceFileW(LPCWSTR a, LPCWSTR b, LPCWSTR c, DWORD f, LPVOID x, LPVOID y) { if (bad_move(a, b) || (c && bad_write(c))) DENY("move file", wstring(b) + L" -> " + a, FALSE); return ReplaceFileW(a, b, c, f, x, y); }
static BOOLEAN WINAPI h_CreateSymbolicLinkW(LPCWSTR a, LPCWSTR to, DWORD f) { DENY("make link", a ? a : L"", FALSE); return CreateSymbolicLinkW(a, to, f); }
static BOOL WINAPI h_SetFileAttributesW(LPCWSTR p, DWORD a) { if (bad_write(p)) DENY("change file", p, FALSE); return SetFileAttributesW(p, a); }
static DWORD WINAPI h_GetFileAttributesW(LPCWSTR p) { if (bad_stat(p)) DENY("look for file", p ? p : L"", INVALID_FILE_ATTRIBUTES); return GetFileAttributesW(p); }
static BOOL WINAPI h_GetFileAttributesExW(LPCWSTR p, GET_FILEEX_INFO_LEVELS l, LPVOID o) { if (bad_stat(p)) DENY("look for file", p ? p : L"", FALSE); return GetFileAttributesExW(p, l, o); }
static bool bad_list(const wchar_t *p) {
	wstring s = p ? p : L""; size_t c = s.find_last_of(L"\\/");
	if (c != wstring::npos && s.find_first_of(L"*?", c) != wstring::npos) return bad_read(s.substr(0, c + 1).c_str());
	return bad_stat(p);
}
static HANDLE WINAPI h_FindFirstFileW(LPCWSTR p, LPWIN32_FIND_DATAW d) { if (bad_list(p)) DENY("list folder", p, INVALID_HANDLE_VALUE); return FindFirstFileW(p, d); }
static HANDLE WINAPI h_FindFirstFileExW(LPCWSTR p, FINDEX_INFO_LEVELS i, LPVOID d, FINDEX_SEARCH_OPS o, LPVOID x, DWORD f) { if (bad_list(p)) DENY("list folder", p, INVALID_HANDLE_VALUE); return FindFirstFileExW(p, i, d, o, x, f); }
static int WINAPI h_SHFileOperationW(LPSHFILEOPSTRUCTW op) {
	for (const wchar_t *p = op->pFrom; p && *p; p += wcslen(p) + 1) if (bad_write(p) && refuse("move to trash", p)) return 5;
	return SHFileOperationW(op);
}

struct Hook { const char *name; void *fn; bool needed; int hits; };
#define H(n) { #n, (void *)h_##n, true, 0 }
#define O(n) { #n, (void *)h_##n, false, 0 }
#define D(n) O(n)
static Hook hooks[] = { H(CreateProcessW), H(ShellExecuteW), H(SetEnvironmentVariableW), H(OpenProcess), H(LoadLibraryExW), H(LoadLibraryW), H(LoadLibraryA), H(CreateFileW), O(CreateFileA),
	{ "_wfsopen", (void *)h_wfsopen, true, 0 }, { "_wfopen", (void *)h_wfopen, false, 0 }, { "_wfopen_s", (void *)h_wfopen_s, false, 0 }, { "fopen", (void *)h_fopen, false, 0 }, O(remove),
	H(DeleteFileW), H(RemoveDirectoryW), H(CreateDirectoryW), H(MoveFileW), O(MoveFileExA), H(ReplaceFileW), H(CreateSymbolicLinkW), H(SetFileAttributesW), H(GetFileAttributesW),
	O(GetFileAttributesExW), H(FindFirstFileW), H(FindFirstFileExW), H(SHFileOperationW) };
// Without one of these the game still starts, and what it can't hold is named in the log.
static Hook doors[] = { D(connect), D(WSAConnect), D(getaddrinfo), D(sendto), D(recvfrom), D(listen), D(closesocket),
	D(PeekMessageW), D(GetClipboardData), D(GetDC), D(ReleaseDC), D(BitBlt), D(GetPixel), D(CoCreateInstance), D(GetMessageW),
	D(GetProcAddress),
};

static const char *UNHELD[] = { "WSASend", "WSASendTo", "WSASendMsg", "WSAConnectByNameA", "WSAConnectByNameW", "WSAConnectByList", "GetAddrInfoW", "GetAddrInfoExA", "GetAddrInfoExW",
	"gethostbyname", "WSAAsyncGetHostByName", "DnsQuery_A", "DnsQuery_W", "DnsQuery_UTF8", "DnsQueryEx", "WinHttpConnect", "InternetConnectA", "InternetConnectW", "InternetOpenUrlA", "InternetOpenUrlW" };

static bool install() {
	std::vector<std::reference_wrapper<Hook>> list(std::begin(hooks), std::end(hooks));
	list.insert(list.end(), std::begin(doors), std::end(doors));
	auto base = (BYTE *)GetModuleHandleW(nullptr);
	auto nt = (IMAGE_NT_HEADERS64 *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
	auto imp = (IMAGE_IMPORT_DESCRIPTOR *)(base + nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress);
	for (; imp->Name; imp++) {
		auto names = (IMAGE_THUNK_DATA64 *)(base + (imp->OriginalFirstThunk ? imp->OriginalFirstThunk : imp->FirstThunk));
		auto slots = (IMAGE_THUNK_DATA64 *)(base + imp->FirstThunk);
		HMODULE lib = GetModuleHandleA((char *)base + imp->Name);
		string from = (char *)base + imp->Name;
		for (auto &c : from) c = (char)tolower((unsigned char)c);
		for (; names->u1.AddressOfData; names++, slots++) {
			// A way to the network that nothing here holds. An update of the game could bring one.
			if (from == "winhttp.dll" || from == "wininet.dll" || from == "dnsapi.dll" || from == "ws2_32.dll" || from == "wsock32.dll")
				for (auto n : UNHELD) if (lib && slots->u1.Function == (ULONGLONG)GetProcAddress(lib, n)) refuse("(door) not held", widen(n));
			for (Hook &h : list) {
				bool same;
				if (IMAGE_SNAP_BY_ORDINAL64(names->u1.Ordinal)) same = lib && slots->u1.Function == (ULONGLONG)GetProcAddress(lib, h.name);
				else same = !strcmp((char *)((IMAGE_IMPORT_BY_NAME *)(base + names->u1.AddressOfData))->Name, h.name);
				if (!same) continue;
				if (!strcmp(h.name, "_wfsopen")) {
					was_wfsopen = (decltype(was_wfsopen))slots->u1.Function;
					was_wfopen = (decltype(was_wfopen))GetProcAddress(lib, "_wfopen");
				}
				if (!strcmp(h.name, "remove")) was_remove = (decltype(was_remove))slots->u1.Function;
				DWORD old; if (!VirtualProtect(&slots->u1.Function, 8, PAGE_READWRITE, &old)) return false;
				slots->u1.Function = (ULONGLONG)h.fn; VirtualProtect(&slots->u1.Function, 8, old, &old); h.hits++;
			}
		}
	}
	// _errno lives in a different import group from the file calls on ucrt.
	for (auto name : { L"api-ms-win-crt-runtime-l1-1-0.dll", L"msvcrt.dll" }) {
		HMODULE own = nullptr; // the library that holds the game's own _wfsopen
		GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, (LPCWSTR)was_wfsopen, &own);
		if (own && own == GetModuleHandleW(name)) was_errno = (decltype(was_errno))GetProcAddress(own, "_errno");
	}
	if (!was_errno) refuse("NOTE", L"error codes for blocked files can't be passed on");
	bool ok = true;
	for (auto &h : hooks) if (h.needed && !h.hits) { ok = false; refuse("MISSING HOOK", widen(h.name)); }
	for (auto &h : doors) if (!h.hits) refuse("(door) missing", widen(h.name));
	return ok;
}

struct GDInit { int level; void *user; void (*init)(void *, int); void (*deinit)(void *, int); };
static void nothing(void *, int) {}
extern "C" __declspec(dllexport) unsigned char guard_init(void *get_proc_address, void *, GDInit *r) {
	r->level = 0; r->init = nothing; r->deinit = nothing;
	wchar_t b[32768]; InitializeCriticalSection(&g_lock);
	GetEnvironmentVariableW(L"DMM_GUARD", b, 100); if (!GetLastError() || GetLastError() != ERROR_ENVVAR_NOT_FOUND) g_block = lower(b) != L"log";
	GetModuleFileNameW(nullptr, b, 32768); g_exe = real_path(b); g_game = g_exe.substr(0, g_exe.find_last_of(L'\\'));
	auto setting = [&](const wchar_t *n) { return GetEnvironmentVariableW(n, b, 32768) ? wstring(b) : wstring(); };
	g_ask = setting(L"DMM_ASK");
	wstring app = setting(L"DMM_GUARD_APP");
	g_appdata = real_path(setting(L"APPDATA").c_str());
	g_user = real_path((g_appdata + L"\\Godot\\app_userdata\\" + (app.empty() ? L"Defilade" : app)).c_str());
	LPWCH env = GetEnvironmentStringsW(), end = env;
	while (*end) end += wcslen(end) + 1;
	g_env.assign(env, end - env + 1); FreeEnvironmentStringsW(env);
	GetWindowsDirectoryW(b, 32768); g_windows = real_path(b);
	g_logfile = setting(L"DMM_GUARD_LOG");
	if (g_logfile.empty()) g_logfile = g_game + L"\\dmm-guard.log";
	if (GetEnvironmentVariableW(L"DMM_GUARD", b, 100) && lower(b) == L"off") return 1;
	if (!install() && g_block) { refuse("STOP", L"a needed hook is missing"); ExitProcess(3); }
	open_doors();
	open_steam(get_proc_address);
	return 1;
}
