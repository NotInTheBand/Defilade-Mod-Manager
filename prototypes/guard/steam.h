// What a mod can do through Steam's library, which works in the player's name and has its own
// way out of the PC. Included by guard.cpp after doors.h.
//
// GodotSteam tells the engine about each of its functions once, at the start. We stand in
// between and put a check in front of those that could hurt somebody. What the game needs for
// lobbies and matches isn't touched at all, so it costs nothing and can't break.
//
// DMM_STEAM=tell (default) reports, ask holds, off does nothing. Holding also needs
// DMM_DOORS=ask, because the answers come the same way. A held call gives back "nothing", as
// if Steam weren't there, and works the next time once the person said yes.
// Web pages, links and the microphone follow DMM_DOORS, like the same things without Steam.
// DMM_STEAM_NAMES=1 lists every function and what we do with it in the log.
//
// The log and the pipe only get our own words and names of functions: never a player's
// number or name, a lobby, or what was sent.

// The parts of Godot's extension interface used here (gdextension_interface.h, Godot 4.7).
namespace gd {
typedef void (*Any)();
typedef Any (*GetProc)(const char *);
struct Info { int type; void *name, *class_name; uint32_t hint; void *hint_string; uint32_t usage; };
struct CallError { int error; int32_t argument, expected; };
typedef void (*Call)(void *, void *, const void *const *, int64_t, void *, CallError *);
typedef void (*PtrCall)(void *, void *, const void *const *, void *);
struct Method {
	void *name, *userdata; Call call; PtrCall ptrcall; uint32_t flags;
	unsigned char has_return; Info *return_info; int return_meta;
	uint32_t count; Info *args; int *args_meta; uint32_t default_count; void **defaults;
};
typedef void (*Register)(void *library, const void *class_name, const Method *);
typedef void (*Construct)(void *, const void *const *);
typedef void (*Destruct)(void *);
enum { NIL = 0, BOOL_ = 1, INT_ = 2, FLOAT_ = 3, STRING_ = 4, STRING_NAME = 21, OBJECT_ = 24 };
static GetProc proc;
static Register add_method;
static int (*type_of)(const void *);
static int64_t (*to_utf8)(const void *, char *, int64_t);
static void (*name_new)(void *, const char *);
static void *(*class_tag)(const void *);
static void (*variant_make)(int, void *, const void *const *, int32_t, CallError *);
static void (*variant_drop)(void *);
static void (*variant_nil)(void *);
static Construct (*constructor)(int, int32_t);
static Destruct (*destructor)(int);
static void (*(*from_variant)(int))(void *, void *);
template <class T> static bool get(T &f, const char *name) { f = (T)proc(name); return f != nullptr; }
static bool open(void *p) {
	proc = (GetProc)p;
	return p && get(add_method, "classdb_register_extension_class_method") && get(type_of, "variant_get_type") && get(to_utf8, "string_to_utf8_chars")
		&& get(name_new, "string_name_new_with_utf8_chars") && get(class_tag, "classdb_get_class_tag") && get(variant_make, "variant_construct")
		&& get(variant_drop, "variant_destroy") && get(variant_nil, "variant_new_nil") && get(constructor, "variant_get_ptr_constructor")
		&& get(destructor, "variant_get_ptr_destructor") && get(from_variant, "get_variant_to_type_constructor");
}
static string text(const void *s) {
	int64_t n = to_utf8(s, nullptr, 0);
	string o(n > 0 ? (size_t)n : 0, 0);
	if (n > 0) to_utf8(s, &o[0], n);
	return o;
}
static string name(const void *string_name) {
	void *s = nullptr;
	const void *args[] = { string_name };
	constructor(STRING_, 2)(&s, args);
	string o = text(&s);
	destructor(STRING_)(&s);
	return o;
}
} // namespace gd

static Doors g_steam = Doors::tell;
static bool g_steam_names = false;
static bool steam_asks() { return g_steam == Doors::ask && g_doors == Doors::ask; }

// What to do with a function.
enum class Way {
	free,    // not touched
	kind,    // a question of its kind
	other,   // unknown to us: reported, never held, because an update of the game may need it
	send,    // to another account: free inside the player's own lobby
	accept,  // the same for a connection that came from outside
	peer,    // the game's own way into a match: only noted when it leads outside the lobby
	lobby,   // tells us which lobby the player is in
	web, page, store, person, invite, setting, microphone,
};
struct Rule { Way way; const char *kind; const char *names; }; // a * at the end stands for any ending
static const Rule RULES[] = {
	{ Way::lobby, "", "joinLobby setLobbyMemberData getLobbyMemberByIndex" },
	{ Way::send, "steam-send", "connectP2P sendMessageToUser sendP2PPacket acceptP2PSessionWithUser acceptSessionWithUser connectToHostedDedicatedServer connectByIPAddress" },
	{ Way::accept, "steam-send", "acceptConnection" },
	{ Way::web, "web", "createHTTPRequest" },
	{ Way::page, "link", "activateGameOverlayToWebPage" },
	{ Way::store, "steam-name", "activateGameOverlayToStore" },
	{ Way::person, "steam-name", "activateGameOverlayToUser" },
	{ Way::invite, "steam-name", "inviteUserToLobby" },
	{ Way::microphone, "microphone", "startVoiceRecording" },
	{ Way::setting, "steam-settings", "setGlobalConfigValue* setConnectionConfigValue* setConfigValue*" },
	{ Way::kind, "steam-settings", "allowP2PPacketRelay setCertificate resetIdentity" },
	{ Way::kind, "steam-browser", "createBrowser loadURL executeJavascript setCookie openDeveloperTools fileLoadDialogResponse" },
	{ Way::kind, "steam-sign-in", "getAuthSessionTicket requestEncryptedAppTicket getEncryptedAppTicket requestStoreAuthURL initiateGameConnection* getCertificateRequest" },
	{ Way::kind, "steam-friends", "getFriendCount getFriendByIndex getFriendGamePlayed getFriendMessage getFriendsGroup* getFriendCountFromSource getFriendFromSourceByIndex getUserSteamFriends getUserSteamGroups "
		"getClanByIndex getClanChatMessage getCoplayFriend* getRecentPlayers enumerateFollowingList getPlayerNickname getProfileItemProperty*" },
	{ Way::kind, "steam-name", "inviteUserToGame replyToFriendMessage setListenForFriendsMessages sendClanChatMessage joinClanChatRoom openClanChatWindowInSteam setPersonaName setRichPresence "
		"createBeacon joinParty advertiseGame sendRemotePlayTogetherInvite startRemotePlayTogether activateGameOverlayRemotePlay* triggerScreenshot writeScreenshot addScreenshotToLibrary addVRScreenshotToLibrary hookScreenshots" },
	{ Way::kind, "steam-items", "consumeItem exchangeItems transferItemQuantity triggerItemDrop generateItems grantPromoItems addPromoItem* startPurchase tradeItems startUpdateProperties submitUpdateProperties "
		"createItem startItemUpdate submitItemUpdate deleteItem setItem* addItem* removeItem* updateItem* subscribeItem unsubscribeItem downloadItem setUserItemVote addAppDependency removeAppDependency addDependency removeDependency "
		"addContentDescriptor removeContentDescriptor installDLC uninstallDLC markContentCorrupt" },
	{ Way::kind, "steam-files", "fileWrite* fileRead* fileDelete fileForget fileShare setSyncPlatforms setCloudEnabledForApp beginFileWriteBatch" },
	{ Way::kind, "steam-progress", "setAchievement clearAchievement indicateAchievementProgress resetAllStats storeStats setStat* updateAvgRateStat uploadLeaderboardScore attachLeaderboardUGC findOrCreateLeaderboard" },
	// The rest is free: what the game itself uses (v0.1.261), what only reads, and what only
	// concerns this game's own window or controllers.
	{ Way::free, "", "run_callbacks steamInit* initRelayNetworkAccess createLobby leaveLobby setLobby* sendLobbyChatMsg addRequestLobbyList* activateGameOverlay activateGameOverlayInviteDialog setPlayedWith "
		"setTimeline* clearTimeline* addTimeline* addInstantaneousTimelineEvent addRangeTimelineEvent startRangeTimelineEvent updateRangeTimelineEvent endRangeTimelineEvent removeTimelineEvent startGamePhase endGamePhase setGamePhase* addGamePhaseTag openOverlayTo* "
		"convert* parse* estimate* cancelAuthTicket beginAuthSession endAuthSession createSocketPair createListenSocket* sendMessageToConnection sendMessages receiveMessages* closeConnection closeListenSocket closeP2P* closeSession* readP2PPacket createPollGroup destroyPollGroup setConnection* flushMessages* configureConnectionLanes "
		"runFrame activateAction* deactivate* stop* triggerVibration* triggerHapticPulse* setLEDColor setDualSense* show* dismiss* inputInit inputShutdown enableDeviceCallbacks setOverlay* filterText initFilterText startPlaytimeTracking "
		"createQueryUGC* sendQuery* releaseQuery* setReturn* download*Leaderboard* load* destroyResult decompressVoice close* release*" },
	{ Way::free, "", "get* is* has* request* find* check* user*" },
};
static const Rule OTHER = { Way::other, "steam-other", "" };
static const Rule PEER = { Way::peer, "", "create_client add_peer connect_p2p" };
static const Rule FREE = { Way::free, "", "" };

static bool in_words(const char *words, const string &name) {
	for (const char *p = words; *p;) {
		const char *end = p;
		while (*end && *end != ' ') end++;
		size_t n = end - p;
		if (n && p[n - 1] == '*' ? !name.compare(0, n - 1, p, n - 1) : name.size() == n && !name.compare(0, n, p, n)) return true;
		p = *end ? end + 1 : end;
	}
	return false;
}
static const Rule &rule_for(const string &cls, const string &name) {
	if (cls.find("Peer") != string::npos) return in_words(PEER.names, name) ? PEER : FREE;
	for (auto &r : RULES) if (in_words(r.names, name)) return r;
	return OTHER;
}

// One function of Steam with a check in front. Never freed: the engine keeps it to the end.
struct Watched {
	const Rule *rule; string name; void *userdata; gd::Call call; gd::PtrCall ptrcall;
	int returns; bool has_return; std::vector<int> args; std::atomic<uint32_t> times{ 0 };
};

static void steam_note(const string &s) { refuse("(steam)", wstring(s.begin(), s.end())); }
// How often, without filling the log: the 1st, 10th, 100th time and so on.
static void steam_count(Watched *w, bool held) {
	uint32_t n = ++w->times, p = 1;
	while (p < n && p < 1000000000) p *= 10;
	if (p == n) steam_note(w->name + " x" + std::to_string(n) + (held ? " held" : ""));
}

// Whether a kind of call may go on. Kinds are ours, so there are only a few.
static bool steam_may(const char *kind, bool only_tell = false) {
	string key = string(kind) + "\tuse";
	std::unique_lock<std::mutex> l(g_door_lock);
	auto it = g_answers.find(key);
	if (it != g_answers.end()) return it->second == Answer::yes;
	bool asks = steam_asks() && !only_tell;
	g_answers[key] = asks ? Answer::wait : Answer::yes;
	g_unsent.push_back((asks ? "ASK\t" : "SAW\t") + key + "\n"); // past the limit, which a mod could use up
	if (!asks) return true;
	// The answer may be there from an earlier game. Most mods try only once, so wait a moment for it.
	g_answered.wait_for(l, std::chrono::milliseconds(150), [&] { return g_answers[key] != Answer::wait; });
	return g_answers[key] == Answer::yes;
}

// --- what was handed over ---------------------------------------------------
struct Given {
	const void *const *a; int64_t n; bool plain; const Watched *w; // plain: without the engine's own type around it
	int type(int i) const { return i >= n ? 0 : plain ? (i < (int)w->args.size() ? w->args[i] : 0) : gd::type_of(a[i]); }
	bool number(int i, int64_t &o) const {
		if (type(i) != gd::INT_) return false;
		if (plain) o = *(const int64_t *)a[i];
		else gd::from_variant(gd::INT_)(&o, (void *)a[i]);
		return true;
	}
	bool text(int i, string &o) const {
		if (type(i) != gd::STRING_) return false;
		if (plain) { o = gd::text(a[i]); return true; }
		void *s = nullptr;
		gd::from_variant(gd::STRING_)(&s, (void *)a[i]);
		o = gd::text(&s);
		gd::destructor(gd::STRING_)(&s);
		return true;
	}
};

// --- who is in the player's lobby --------------------------------------------
// Asked of Steam itself, not of the mod.
static std::atomic<uint64_t> g_lobbies[32];
static std::atomic<unsigned> g_next_lobby{ 0 };
static void remember_lobby(uint64_t id) {
	for (auto &l : g_lobbies) if (l.load(std::memory_order_relaxed) == id) return;
	g_lobbies[g_next_lobby++ % 32] = id;
}
static bool is_person(uint64_t id) { return id >> 52 == 0x011; } // a player's account in public Steam
struct Matchmaking {
	void *self = nullptr;
	int (*count)(void *, uint64_t) = nullptr;
	uint64_t (*member)(void *, uint64_t, int) = nullptr;
	bool find() {
		if (self) return true;
		HMODULE m = GetModuleHandleW(L"steam_api64.dll");
		if (!m) return false;
		count = (decltype(count))(void *)GetProcAddress(m, "SteamAPI_ISteamMatchmaking_GetNumLobbyMembers");
		member = (decltype(member))(void *)GetProcAddress(m, "SteamAPI_ISteamMatchmaking_GetLobbyMemberByIndex");
		void *s = nullptr;
		for (auto name : { "SteamAPI_SteamMatchmaking_v009", "SteamAPI_SteamMatchmaking_v010" })
			if (auto f = (void *(*)())(void *)GetProcAddress(m, name)) { s = f(); break; }
		if (!count || !member || !s) return false;
		self = s;
		return true;
	}
};
static std::mutex g_steam_lock;
// How many lobbies the player is in, and whether `id` is in one of them.
static int own_lobbies(uint64_t id, bool *with) {
	static Matchmaking m;
	std::lock_guard<std::mutex> l(g_steam_lock);
	int own = 0;
	if (!m.find()) return 0;
	for (auto &x : g_lobbies) {
		uint64_t lobby = x;
		if (!lobby) continue;
		int n = m.count(m.self, lobby);
		bool in = false;
		// Steam names the members only to those who are in it.
		for (int i = 0; i < n && i < 250; i++) {
			uint64_t who = m.member(m.self, lobby, i);
			in |= who != 0;
			if (who && who == id && with) *with = true;
		}
		own += in;
	}
	return own;
}
static bool in_own_lobby(uint64_t id) {
	static std::atomic<uint64_t> last{ 0 };
	static std::atomic<ULONGLONG> when{ 0 };
	if (!is_person(id)) return false;
	ULONGLONG now = GetTickCount64();
	if (last == id && now - when < 3000) return true; // some send hundreds of times a second
	bool with = false;
	own_lobbies(id, &with);
	if (with) { when = now; last = id; }
	return with;
}
// The account at the other end of a connection. 0 if Steam doesn't say.
static uint64_t other_end(int64_t connection) {
	HMODULE m = GetModuleHandleW(L"steam_api64.dll");
	if (!m) return 0;
	auto info = (bool (*)(void *, uint32_t, void *))(void *)GetProcAddress(m, "SteamAPI_ISteamNetworkingSockets_GetConnectionInfo");
	void *self = nullptr;
	for (auto name : { "SteamAPI_SteamNetworkingSockets_SteamAPI_v013", "SteamAPI_SteamNetworkingSockets_SteamAPI_v012" })
		if (auto f = (void *(*)())(void *)GetProcAddress(m, name)) { self = f(); break; }
	alignas(8) char b[8192] = ""; // it begins with who it is: kind, length, number
	if (!info || !self || !info(self, (uint32_t)connection, b) || *(int *)b != 16) return 0;
	uint64_t id; memcpy(&id, b + 8, 8);
	return id;
}

static string web_host(const string &url) {
	size_t at = url.find("://");
	string h = at == string::npos ? "" : url.substr(at + 3);
	h = h.substr(0, h.find_first_of("/\\?#"));
	if ((at = h.rfind('@')) != string::npos) h = h.substr(at + 1);
	if (!h.empty() && h[0] == '[') h = h.substr(1, h.find(']') - 1);
	else h = h.substr(0, h.find(':'));
	for (auto &c : h) c = (char)tolower((unsigned char)c);
	while (!h.empty() && h.back() == '.') h.pop_back();
	return h.empty() ? "an unclear address" : h;
}

// True if the call may go on.
static bool steam_door(Watched *w, const Given &g) {
	const Rule &r = *w->rule;
	int64_t n = 0;
	string s;
	switch (r.way) {
		case Way::lobby: {
			if (!g.number(0, n) || !n) return true;
			if (w->name == "joinLobby" && own_lobbies(0, nullptr) > 0) steam_note("another lobby while in one");
			remember_lobby((uint64_t)n);
			return true;
		}
		case Way::peer:
			if (w->times == 0 && g.number(0, n) && is_person((uint64_t)n) && !in_own_lobby((uint64_t)n)) { ++w->times; steam_note(w->name + " to somebody outside the lobby"); }
			return true;
		case Way::send:
		case Way::accept:
			if (r.way == Way::accept) { if (g.number(0, n)) n = (int64_t)other_end(n); }
			else if (!g.number(0, n) && g.text(0, s)) { // "steamid:" and the number, in some versions
				size_t d = s.find_first_of("0123456789");
				if (d != string::npos) n = (int64_t)strtoull(s.c_str() + d, nullptr, 10);
			}
			if (in_own_lobby((uint64_t)n)) return true;
			break;
		case Way::web:
			for (int i = 0; i < 3 && s.empty(); i++) g.text(i, s);
			return ask("web", web_host(s)) == Answer::yes;
		case Way::page: {
			g.text(0, s);
			wstring u(s.size() + 1, 0);
			u.resize(MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), &u[0], (int)u.size()));
			return link_opens(u);
		}
		case Way::microphone: return ask("microphone", "use") == Answer::yes;
		case Way::store:
		case Way::person:
			// Steam's window opens in front of the player, who then decides in there.
			if (just(g_touched, 3000)) return true;
			break;
		case Way::invite: {
			// The game does this too, some time after a click, for example once the lobby is open.
			static std::atomic<ULONGLONG> minute{ 0 };
			static std::atomic<int> sent{ 0 };
			ULONGLONG now = GetTickCount64();
			if (now - minute > 60000) { minute = now; sent = 0; }
			if (just(g_touched, 30000) && ++sent <= 5) return true;
			break;
		}
		case Way::setting: {
			// Only those that switch off a check or could show the player's internet address:
			// without sign-in, without encryption, direct connections and what helps them.
			int at = !w->name.compare(0, 13, "setConnection") ? 1 : 0;
			if (g.number(at, n) && n != 23 && n != 34 && n != 52 && !(n >= 103 && n <= 110)) return true;
			break;
		}
		default: break;
	}
	bool yes = steam_may(r.kind, r.way == Way::other);
	steam_count(w, !yes);
	return yes;
}

static void watched_call(void *u, void *self, const void *const *a, int64_t n, void *ret, gd::CallError *e) {
	auto w = (Watched *)u;
	if (steam_door(w, { a, n, false, w })) return w->call(w->userdata, self, a, n, ret, e);
	if (e) e->error = 0;
	gd::CallError ignored{};
	if (w->has_return && w->returns != gd::NIL && ret) gd::variant_make(w->returns, ret, nullptr, 0, &ignored);
}
static void watched_ptrcall(void *u, void *self, const void *const *a, void *ret) {
	auto w = (Watched *)u;
	if (steam_door(w, { a, (int64_t)w->args.size(), true, w })) return w->ptrcall(w->userdata, self, a, ret);
	if (!w->has_return || !ret) return;
	switch (w->returns) {
		case gd::BOOL_: *(unsigned char *)ret = 0; return;
		case gd::INT_: case gd::FLOAT_: case gd::OBJECT_: memset(ret, 0, 8); return;
		case gd::NIL: gd::variant_drop(ret); gd::variant_nil(ret); return;
	}
	if (auto drop = gd::destructor(w->returns)) drop(ret);
	if (auto make = gd::constructor(w->returns, 0)) make(ret, nullptr);
}

static void h_add_method(void *library, const void *cls, const gd::Method *m) {
	static std::atomic<bool> first{ true };
	if (first.exchange(false)) steam_note("in place");
	string name = gd::name(m->name), of = gd::name(cls);
	const Rule &r = rule_for(of, name);
	if (g_steam_names) steam_note("name " + of + "." + name + " " + (r.way == Way::free ? "free" : *r.kind ? r.kind : "watched"));
	if (r.way == Way::free) return gd::add_method(library, cls, m);
	auto w = new Watched;
	w->rule = &r; w->name = name; w->userdata = m->userdata; w->call = m->call; w->ptrcall = m->ptrcall;
	w->has_return = m->has_return; w->returns = m->has_return && m->return_info ? m->return_info->type : 0;
	for (uint32_t i = 0; i < m->count; i++) w->args.push_back(m->args[i].type);
	gd::Method ours = *m;
	ours.userdata = w;
	if (m->call) ours.call = watched_call;
	if (m->ptrcall) ours.ptrcall = watched_ptrcall;
	gd::add_method(library, cls, &ours);
}

// --- getting in between ------------------------------------------------------
static gd::Any steam_proc(const char *name) {
	if (name && !strcmp(name, "classdb_register_extension_class_method")) return (gd::Any)h_add_method;
	return gd::proc(name);
}
// Whether a library uses Steam's. By that and not by its name, so a renamed one counts too.
static bool uses_steam(HMODULE m) {
	auto base = (BYTE *)m;
	auto nt = (IMAGE_NT_HEADERS64 *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
	auto &dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
	if (!dir.VirtualAddress) return false;
	for (auto i = (IMAGE_IMPORT_DESCRIPTOR *)(base + dir.VirtualAddress); i->Name; i++)
		if (!_stricmp((char *)base + i->Name, "steam_api64.dll")) return true;
	return false;
}
typedef unsigned char (*Entry)(gd::GetProc, void *, void *);
static Entry g_entries[4];
template <int N> static unsigned char steam_entry(gd::GetProc, void *library, void *init) { return g_entries[N](steam_proc, library, init); }
static const Entry OUR_ENTRIES[4] = { steam_entry<0>, steam_entry<1>, steam_entry<2>, steam_entry<3> };
// The engine asks an extension for one thing only: where it begins.
static FARPROC WINAPI h_GetProcAddress(HMODULE m, LPCSTR name) {
	FARPROC f = GetProcAddress(m, name);
	if (!f || g_steam == Doors::off || !gd::proc || (ULONG_PTR)name < 0x10000 || !m || ((ULONG_PTR)m & 3) || m == GetModuleHandleW(nullptr) || !uses_steam(m)) return f;
	std::lock_guard<std::mutex> l(g_steam_lock);
	for (int i = 0; i < 4; i++) {
		if (g_entries[i] && g_entries[i] != (Entry)(void *)f) continue;
		g_entries[i] = (Entry)(void *)f;
		return (FARPROC)(void *)OUR_ENTRIES[i];
	}
	steam_note("missing: too many libraries for Steam");
	return f;
}
// One that is already open has asked for the engine's functions but not used them yet. It keeps
// them in its own data, and there we change the one.
static int change_kept(HMODULE m) {
	int changed = 0;
	auto base = (BYTE *)m;
	auto nt = (IMAGE_NT_HEADERS64 *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
	auto s = IMAGE_FIRST_SECTION(nt);
	for (int i = 0; i < nt->FileHeader.NumberOfSections; i++) {
		if (!(s[i].Characteristics & IMAGE_SCN_MEM_WRITE)) continue;
		auto p = (void **)(base + s[i].VirtualAddress);
		for (size_t n = s[i].Misc.VirtualSize / 8; n--; p++) if (*p == (void *)gd::add_method) { *p = (void *)h_add_method; changed++; }
	}
	return changed;
}

// Call it with the engine's get_proc_address, from the function the engine starts us with.
static bool open_steam(void *get_proc_address) {
	wchar_t b[64];
	wstring m = GetEnvironmentVariableW(L"DMM_STEAM", b, 64) ? lower(b) : wstring();
	g_steam = m == L"ask" ? Doors::ask : m == L"off" ? Doors::off : Doors::tell;
	g_steam_names = GetEnvironmentVariableW(L"DMM_STEAM_NAMES", b, 64) && !wcscmp(b, L"1");
	if (g_steam == Doors::off) return true;
	auto fail = [](const wchar_t *why) { g_steam = Doors::off; refuse("(steam) missing", why); return false; };
	if (!gd::open(get_proc_address)) return fail(L"the engine's functions");
	void *name = nullptr;
	gd::name_new(&name, "Steam");
	bool late = gd::class_tag(&name) != nullptr;
	gd::destructor(gd::STRING_NAME)(&name);
	if (late) return fail(L"Steam's functions were there before us");
	HANDLE all = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
	MODULEENTRY32W e; e.dwSize = sizeof e;
	bool ok = true;
	if (all != INVALID_HANDLE_VALUE) {
		for (BOOL more = Module32FirstW(all, &e); more; more = Module32NextW(all, &e))
			if (e.hModule != GetModuleHandleW(nullptr) && uses_steam(e.hModule) && !change_kept(e.hModule)) ok = false;
		CloseHandle(all);
	}
	if (ok) steam_note("ready"); // "in place" follows once GodotSteam tells of its first function
	return ok ? true : fail(L"the place where GodotSteam keeps them");
}
