# Chapter 11 — Network: a game that was built to be online, and boots as if it were not

**The question.** The servers of the 2010 online mode are gone. What does the executable still carry of it, what does the single-player game
silently depend on, and what must a port keep, stub or leave behind? The investigation starts from the class names (`Quazal`, `Net`, `ATVNet`),
follows the one object that the rest of the game talks to (`cATVNetManager`), reads the tables that name its states, and ends on a surprise:
the two tuning variables whose names start with `NetTemp/` are not network settings at all.

Order of the analysis: what is linked and where it sits (§1), how the game boots the layer and consults it (§2), where the servers were and how the
login went (§3), the peer-to-peer game model (§4), the Xbox-Live-shaped session layer and the Rendez-Vous back end behind a closed switch (§5), the
data and screens (§6), the tuning variables (§7), then the balance sheet "dead / alive / to be reproduced" (§8 and §9). **[obs]** marks a claim
measured by [`specs/checks/check_network.py`](../../specs/checks/check_network.py) (44 checks, about 2 s); **[inf]** is an inference (most
often a reading of decompiler output, which no check locks); **[?]** an unknown. Code excerpts are **disassembler or decompiler output**, not
original source. Credentials found in the binary are deliberately **not reproduced**.

## Summary: what the code settled

| Question | Answer | Mark |
|---|---|---|
| Which middleware? | **Quazal NetZ + Rendez-Vous** (copyright 1998-2008), statically linked: 414 RTTI classes in `Quazal`, no DLL, `ws2_32.dll` only (36 imports, UDP overlapped I/O) | [obs] |
| The studio's own layers? | `Net` (56 classes), `ATVNet` (5), `SSNet` (2), 10 global `cATVNetDO*` duplicated-object classes; the prefix `ATV` is older than this game | [obs] |
| How big is it? | **790,187 bytes = 9.9 % of `.text`**: Quazal with zlib 476,415 plus the studio network layer 313,772 (disjoint zones of [chapter 14](14-middleware.md) §1). The four zones of §1.3 sum to 855,740 (10.7 %) but overlap the Havok blocks | [obs] arithmetic, [inf] zone limits |
| Who talks to it? | one global, `cATVNetManager` at `0xd64e18`, built at **every boot** and read by **193 functions** (front end, HUD, race logic, main `Update`) | [obs] |
| Does the offline game care? | yes, once per frame: `Update` (`0x4b2670`) reads the manager's mode and tests for 3 and 2 (**LAN** and **ONLINE**) to decide whether the step is a networked one | [obs] |
| Where were the servers? | three Rendez-Vous environments (`splitsecpcdevb`, `splitsecpcdeva`, `splitsecpclive` `.quazal.net`); the selector has the static value 2, so the shipped build points at **live**, and nothing writes it | [obs] |
| Is there a LAN mode that needs no server? | the front-end menu has a **LAN** entry and the session code has a LAN branch (discovery by NetZ); whether it works in the shipped PC build is not known | [obs] existence, [?] behaviour |
| Is the Rendez-Vous back end (`Net::RV`) alive? | its only constructor sits behind a flag (`0xd91d8c`) that is read three times, **never written**, and lives in `.bss` | [obs] |
| What are `NetTemp/FixTickRate` and `NetTemp/TickRateMax`? | the **frame-loop tick controls** of chapter 3; they have nothing to do with the network | [obs] |
| What does a port need? | a manager stub whose mode is NONE, the Online/LAN menu behaviour, the three multiplayer game modes as data, and the constants of §7 | [inf] |

---

## 1. What is linked, and where it sits

### 1.1 The classes
RTTI gives, per namespace **[obs]**:

| Namespace | Classes | What it is |
|---|---|---|
| `Quazal` | 414 (56 of them templates) | the middleware: NetZ core, duplicated objects, session, 23 `*Client` Rendez-Vous services, the generated DDL classes |
| `Net` | 56 (18 in `Net::RV`, 14 named `cLive*`) | the studio's platform-neutral layer: tasks, rooms, friends, invites, records, messages |
| `ATVNet` | 5 | the game-specific manager, event slots, mappings, an update filter, the voice handler |
| `SSNet` | 2 | `cNetSerialisationManager`, `cNetSerialisationPlayer` |
| `ATVNetMessages` | 1 | `cATVNetMessages`, a UI command handler (derives from `AppGfx::cCommandHandler`) for network error pop-ups |
| global | 10 `cATVNetDO*` | the duplicated objects the game replicates (§4), each with a `_DO_` and a `_DOC_` companion in `Quazal` |

> **A counting trap (logged as an error).** `docs/15` gives "Quazal 398 classes". The same RTTI file yields 414 names ending in `@Quazal@@`
> (and `rtti-hierarchy.tsv` 411 rows). The difference is the counting rule, not the data; this chapter uses the 414 that the check recomputes.

The Rendez-Vous services present as client classes **[obs]** are Authentication, AccountManagement, Friends, Messaging, MatchMaking, NATTraversal,
Competition and SecureConnection, plus leaderboard, player and validation protocol clients (23 `*Client` classes in all). The Quazal sources are
named in the binary by their file names (`Session.cpp`, `JobJoinSession.cpp`, `ObjDupProtocol.cpp`, `CompetitionClient.cpp`…), and the studio's code
by 14 generated `.\NetZ\*DDL.cpp` files, `LiveWrapper\PCLiveData.cpp` and `LiveWrapper\ATVGameSessionDDL.cpp`.

### 1.2 The imports: statically linked, UDP, and no Games for Windows Live
**[obs]** `ws2_32.dll` is imported with 36 functions, among them `WSASendTo`, `WSARecvFrom`, `WSAGetOverlappedResult` and `WSAWaitForMultipleEvents`
(overlapped datagram I/O, which is what NetZ does); `wininet.dll` with **one** function, `InternetGetConnectedState`. There is **no** `xlive.dll`
import and no Quazal DLL. The names `XSession…`, `XUID`, `XNKID` found in strings (§5) are therefore internal.

`InternetGetConnectedState` has a single call site, `0xa1237f`, in `0xa12360`, called only by `0xa12480` **[obs]**: a connectivity probe that stores the
boolean result and three flags derived from the returned state word in a platform object (`+0x1f9..0x1fb`) **[inf]**. Two front-end messages
(`TEXT_NOT_ALLOWED_ONLINE_CABLE_DISCONNECTED`, `…_NO_LIVE_CONNECTION`) are used by `0x47ec70`, the handler of the Online menu entry **[obs]**; that they are
fed by this probe is **[inf]**.

### 1.3 Four zones of code
Grouping the virtual-table entries by address shows four blocks **[obs]** for the census (1,055 Quazal virtual functions, 93.8 % inside the three
Quazal blocks; 288 for `Net`/`ATVNet`/`SSNet`, 92.4 % inside the two studio blocks); the exact limits below are **[inf]**:

| Zone | Content | Functions | Bytes |
|---|---|---|---|
| `0x590000`–`0x5fffff` | NetZ core: sessions, stations, ObjDup, jobs, streams | 3,320 | 419,003 |
| `0x870000`–`0x888fff` | game layer: `cATVNetManager`, event slots, the 10 DOs and their DDL | 802 | 95,541 |
| `0x9fd000`–`0xa35fff` | `Net` layer, `LiveWrapper`, `ATVGameSession`, tasks, rooms | 1,595 | 218,231 |
| `0xaf0000`–`0xb0ffff` | Rendez-Vous clients and protocols | 923 | 122,965 |
| **total (census zones)** | | **6,640** | **855,740** (10.7 % of 7,970,705) |

**Correction [obs].** These four zones are the census zones of this chapter, not disjoint library zones. The zones `0x590000`-`0x5fffff` and
`0xaf0000`-`0xb0ffff` overlap the two Havok blocks by 348 functions and 65,547 bytes, so 855,740 bytes overstate the network code. The zones of
[chapter 14](14-middleware.md) §1, which are disjoint and bounded by the first and last Quazal-only functions, give Quazal NetZ 353,775 bytes, the Rendez-Vous clients
101,086, zlib 21,554 (inside the NetZ range) and the studio layers 313,772 (the first and third rows above: 95,541 + 218,231): **790,187 bytes, 9.9 %** of `.text`
(`check_middleware_usage.py`). The third row also lies inside the wide Scaleform zone of [chapter 10](10-interface.md) (superseded there). 855,740 minus
65,547 is 790,193, six bytes from 790,187; the six bytes are not accounted for. Zone limits stay **[inf]** to a few functions.

```mermaid
flowchart TB
    subgraph GAME["Game (main thread)"]
        UPD["Update 0x4b2670<br/>networked flag"]
        FE["Front end 0x44xxxx-0x48xxxx<br/>Online, LAN, lobby, leaderboards"]
        HUD["HUD, race logic<br/>193 readers in all"]
    end
    UPD --> MGR
    FE --> MGR
    HUD --> MGR
    MGR["cATVNetManager 0xd64e18<br/>ATV layer 0x870000-0x888fff"]
    MGR --> NM["cNetworkManager<br/>mode, back ends<br/>Net layer"]
    MGR --> SLOTS["cATVNetEventSlotManager<br/>10 duplicated objects"]
    NM --> LIVE["cLive* session layer<br/>XSession-shaped, LiveWrapper"]
    LIVE --> PC["Quazal::ATVGameSession<br/>PCLiveData.cpp"]
    PC --> RV["Rendez-Vous clients<br/>login, matchmaking, friends"]
    PC --> NETZ["NetZ core + ObjDup<br/>UDP via ws2_32"]
    SLOTS --> NETZ
    NM -.->|"only if flag 0xd91d8c == 1"| RVI["Net::RV interface<br/>18 classes"]
```

---

## 2. The manager that every boot builds

### 2.1 Built unconditionally, read everywhere
**[obs]** Bootstrap step 7 of chapter 3 (`0x4119a0`) allocates `0x770` bytes and calls the constructor `0x872c40`, which stores the object in the global
`0xd64e18` and then builds, in order: the mappings (`0x87dc40`), the base `cNetworkManager` part (`0xa2af90`), the event-slot manager (`0x87c300`), the
Live room-info helper (`0xa2e870`), six further components (`0x872690`, `0x883050`, `0x8763d0`, `0x87dfc0`, `0x871110`, `0x880730`), and finally calls `cNetworkManager::Init` (`0xa2b080`).
`0x410be0` is a lazy accessor with the same body (it builds the object if the global is still empty) and is the only other caller of the constructor.
The global has **378** absolute references from **193** functions **[obs]**: 68 in the front end (`0x43`–`0x48`), 19 in the application block `0x41xxxx`,
15 in gameplay (`0x4a`–`0x4d`), 30 in HUD and UI (`0x78`–`0x80`), 48 in the ATV layer itself, 8 in `0xab`, 5 in `0x51`.

`Init` sets the mode field (`+8`) to **1** once the back ends exist **[obs]** (the `mov [esi+8], 1` is unique in the first 0x90 bytes). Its
last argument is a constant (`0x531b56a3`) handed to the RV interface if there is one **[inf]**; the first two boolean arguments are static `1`
(`0xd43a18`, `0xd43a19`), the third is the flag of §5.2, and the fourth is the static value **12** (`0xd43a14`), stored at `+0x70` and passed to the room manager
(a slot count? **[?]**: the online player limit is not established).

### 2.2 The modes
**[obs]** The names of the modes sit in a table at `0xd57e80` as (value, name) pairs: `0` UNINITIALISED, `1` NONE, `3` LAN, `2` ONLINE, and after them the
three transition names `Swap:ONLINE`, `Swap:LAN`, `ENDING`, then `7` ERROR. `cNetworkManager::SetMatchmakerMode` (`0xa2a730`, log line
`cNetworkManager::SetMatchmakerMode(%d)`) accepts only the requests 1, 2 and 3 **[inf]**, and `Update` (`0xa2b1f0`) both ticks the active back end and
completes the swaps **[inf]**. Read from the decompiler output:

```mermaid
stateDiagram-v2
    [*] --> NONE: Init sets mode 1
    NONE --> ONLINE: request 2<br/>starts back end at +0x10
    NONE --> LAN: request 3<br/>starts back end at +0xc
    ONLINE --> SwapLAN: request 3<br/>stops back end
    LAN --> SwapONLINE: request 2<br/>stops back end
    ONLINE --> ENDING: request 1
    LAN --> ENDING: request 1
    SwapLAN --> NONE: teardown done
    SwapONLINE --> NONE: teardown done
    ENDING --> NONE: teardown done
```

The numeric mapping (2 = ONLINE, 3 = LAN) is consistent with the table, with the transitions and with the main `Update` (below). The values the table
carries for the three transition names (2, 2, 2) do not match the 4, 5, 6 that the code uses: **[?]** (the table is probably (value, name) only for the first
four entries).

### 2.3 What the main `Update` does with it
**[obs]** At the top of `0x4b2670` the code loads `[0xd64e18]`, reads `[+8]`, compares it with 3 and then with 2, and sets a boolean (the pseudo-code
variable `uStack_162c._3_1_`). That boolean then gates, among others, a call to `0x4b06f0`, the update of a pending flag in `0xd66ad0`, and the
condition of the tick loop (`networked || vfunc+4() == 3`). A second function, `0x870070`, answers "may the networked race simulate?": it returns
false without a room (`+0xb8`), true when the room state is **6** (LOADING) and true when it is **7** (PLAYING) once a start time has passed **[obs]**
for the instruction pattern, **[inf]** for the reading.

For a port that never goes online the consequence is simple: the mode stays NONE (1), the flag is false, and every branch tested above takes its
offline side.

```text
; 0x4b2670, start of Update (disassembly)
mov eax, [0xd64e18]     ; cATVNetManager
mov eax, [eax + 8]      ; mode
cmp eax, 3              ; LAN
je  networked
...                     ; cmp eax, 2 : ONLINE
```

---

## 3. The servers and the login

### 3.1 Three environments, one shipped
**[obs]** `0xa25970` fills a settings object (host string at `+4`, port at `+8`, then the game name `Split Second`, the strings `Login` and `Password` and two
secret strings) from a selector, the dword at `0xd57d20`:

| Selector | Host | Port |
|---|---|---|
| 0 | `splitsecpcdevb.quazal.net` | `0x2ac6` (10950) |
| 1 | `splitsecpcdeva.quazal.net` | `0x2aa8` (10920) |
| anything else | `splitsecpclive.quazal.net` | `0x7990` (31120) |

The selector's **static value is 2** (it is initialised data), it has a **single reference** (the read at `0xa25971`) and **no code writes it** **[obs]**: the
shipped executable always connects to the live environment, and the other two are development servers that no run-time path can select. The two
secret strings (one for dev, one for live) are hard-coded; they are not copied here.

### 3.2 Login and services
**[obs]** After the login, five services are bound, each with its own failure string: Messaging, Friends, AccountManagement, NATTraversal and Matchmaking
(`0xa26e00`). The strings `Login to RendezVous succeeded.` / `failed.`, `InvalidUsername`, `InvalidPassword` and an account-creation path
(`Creating account failed`, `Account created successfully`) show the flow; the result handler `0xa27400` maps the two invalid-credential strings to
codes `0x29a` and `0x299` **[inf]** (decompiler output). A hard-coded test account is used by the creation path **[obs]** (the strings exist; not reproduced).

### 3.3 With the servers gone
**[ctx]** The original servers were shut down; the analysis is static and never contacts anything, so "offline" is a premise, not a measurement.
What the code does when the login cannot succeed is only partly known: the front end has an error path (`TEXT_WIN32_RENDEZ_VOUS_ERROR`, used by `0x452f40`, the
"connection lost" handler **[obs]**) and a log line "Logged out from Rendez-Vous." / "RendezVous disconnected.". Whether a bounded timeout is used or
the UI can wait indefinitely is **[?]**.

---

## 4. The game model: peers, duplicated objects, hosts that move

### 4.1 Ten objects
NetZ replicates *duplicated objects* (DOs): a master copy on one station, duplicates on the others, with ownership that can **migrate** when a station
leaves. The game defines ten, each with a generated schema (DDL). Ten `BasicUpdateProtocol<cATVNetDS…>` instances exist (GameModeData, GameSetupData, NemesisTruckUpdater, PeerStateData, PhysicsObjectUpdater, PlayerDOHandles, PlayerData, PlayerUpdater, RoomStateData, VehicleData) **[obs]**. Field names are the strings found beside each schema; the roles are **[inf]**:

| DO | Data structure fields seen in strings | Role **[inf]** |
|---|---|---|
| `cATVNetDORoomState` | `mState`, `mTotalSlots`, `mInviteSlots` | the room's state machine, owned by the host |
| `cATVNetDOGameSetup` | `mTrack`, `mGameModeIndex`, `mAIDifficulty`, `mNumPlayers`, `mEventStartTime`, `mRankedMatchStartTime`, `mPhysicsHandle` | what is about to be raced |
| `cATVNetDOPeerGameState` | peer state | per-station state machine (§4.2) |
| `cATVNetDOPlayerSetup` | `mColour`, `mScore`, `mRaceFormGuide`, `mRaceForm`, `mBuildNumber`, `mAnchovies` | per-player data: colour, score, rating, car build number, and `mAnchovies` (probably elimination-mode data: the `cAnchovyElimination*` names point to that mode **[?]**) |
| `cATVNetDOPlayerDOHandles` | `mPlayerUpdater`, `mPlayerSetup`, `mPeerState`, `mEventUpdater`, `mIsHumanPlayer`, `mStartedAsHumanPlayer` | the bundle of references for one slot |
| `cATVNetDOPlayerUpdater` | `mTrackNodeIndex`, `mTargetSteer`, `mSessionClockTime`, `mPackedVelocity` | the per-tick vehicle state sent by its owner; "out-of-order update detected" compares time stamps |
| `cATVNetDOEventBase` / `cATVNetDOGameModeUpdater` | game-mode data | the mode logic (race, Nemesis, Elimination) |
| `cATVNetDOPhysicsObjectUpdater` | `mUpdaters`, "HAVOKBODIES: Transmitting/Receiving 0x%08X (ID Index %d)" | physics bodies shared by id index |
| `cATVNetDONemesisTruckUpdater` | truck state | the AI trucks of the survival mode |

Two Live-flavoured DOs (`cLiveDOStation`, `cLiveDORoom` with player counts) and `cNetChatParticipant` complete the set **[obs]** (names and DDL files).

### 4.2 Two state machines
**[obs]** The name tables are in `.data`:

| Room state (`0xd46df4`) | Peer state (`0xd46e38`) |
|---|---|
| UNDEFINED, IN_LOBBY, IN_COUNTDOWN, ARBITRATING, ARBITRATION_ABORTED, EXCHANGING_DATA, LOADING, PLAYING, SOMEONE_FINISHED, EVERYONE_FINISHED | UNDEFINED, JOINING_ROOM, IN_LOBBY, ARBITRATING, EXCHANGING_DATA, EXCHANGE_DATA_FAILED, EXCHANGED_DATA, LOADING, READY_TO_PLAY, PLAYING, FINISHED, POST_RACE (and `LOST_CONNECTION` as a separate string) |

```mermaid
stateDiagram-v2
    [*] --> IN_LOBBY
    IN_LOBBY --> IN_COUNTDOWN: host starts the countdown
    IN_COUNTDOWN --> ARBITRATING: timer ends
    ARBITRATING --> EXCHANGING_DATA: all stations arbitrated
    ARBITRATING --> ARBITRATION_ABORTED: a station fails
    ARBITRATION_ABORTED --> IN_LOBBY
    EXCHANGING_DATA --> LOADING: every peer has every DO
    LOADING --> PLAYING: all READY_TO_PLAY, or timeout
    PLAYING --> SOMEONE_FINISHED
    SOMEONE_FINISHED --> EVERYONE_FINISHED
    EVERYONE_FINISHED --> IN_LOBBY: return to lobby countdown
    PLAYING --> IN_LOBBY: not enough players
```

The edges are read from the log strings of the host code (`0x881750`–`0x882440`: "Returning to Lobby due to insufficient players", "No peer is at
LOADING! Returning room to lobby", "At least one peer is ready, so we can start early", "Timed out waiting for peers to load", "Nobody is still
playing…everyone must have finished"): **[inf]**; the order of the state names is **[obs]**. The "arbitration" step is the Xbox Live term for agreeing on
the session members before a ranked match; `Station … is still arbitrating` lines show that the host waits for it.

### 4.3 Who simulates what
The host populates the slots with AI when there are fewer humans than places (`Host_PopulateSlots`), then **spreads the AI updaters and the Nemesis
truck updaters over the stations** (`HostMigrateAIUpdatersLoadBalanced`: "Kept an AI updater for ourselves", "Migrated an AI updater to %d") **[obs]**
(strings in `0x87a4d0`). Each station therefore simulates its own car and a share of the AI, and the others receive snapshots. The game-in-progress
check and the shared Havok body ids point the same way. This is **not** deterministic lockstep: a time stamp per update and migration callbacks exist, and
there is no input-recording protocol among the DOs **[inf]**. The step is still the 60 Hz fixed step of chapter 3, with the same tick controls.

A worker (`cKeepNetZAlive`: "worker waiting / running / quitting", strings `0x882d30`–`0x883000` **[obs]**) probably keeps NetZ serviced while the main
thread is busy loading **[inf]**; `UpdateNetZ()` logs a warning when it was last called more than a threshold ago (the compare against `0.5` is in decompiler
output) **[inf]**. Players joining and leaving are queued by a `cPlayerJoinLeaveManager`, an idle-kick timer exists (§7) and a *race form* rating
(§7) is written back at the end of the race.

---

## 5. Two layers over the middleware

### 5.1 The Xbox 360 session API, re-implemented
**[obs]** Ten operation strings in `0xa31a30`–`0xa31f80` name the Xbox 360 session calls: `DO X SESSION CREATE`, `MODIFY`, `JOIN LOCAL`, `JOIN REMOTE`,
`START`, `ARBITRATION REGISTER`, `END`, `LEAVE LOCAL`, `LEAVE REMOTE`, `DELETE`, plus `XSessionMigrate`, `XEnumerate`, `XSessionArbitrationRegister called with
mSession…`, `XNKID` blacklists, `XUID`, and `True Skill` writes. The tasks around them (`cLiveCreateRoom`, `cLiveJoinRoom`, `cLiveLeaveRoom`,
`cLiveFindRoom`, `cLiveInRoom`) log the sequence "Create NetZ → create XSession → join local players → modify slot counts". The PC implementation is
the `LiveWrapper\PCLiveData.cpp` / `ATVGameSession` pair, which calls Rendez-Vous for matchmaking ("Querying Matchmaking", "Matched sessions
found", "Probe stations", "NATEcho", "RVSecure") and NetZ for the data path **[inf]**.

The same layer carries the traces of two other platforms: `cNPJoinRoom::Cancel()` (a PlayStation Network "NP" variant) and the leaderboard file's comments
(§6) that name PS3 `NPID`, Xenon `XLeaderboardID` and Rendez-Vous `RVID` **[obs]**. The online code was written for the consoles first and ported to
Quazal on PC **[inf]**.

### 5.2 The Rendez-Vous interface behind a closed switch
`Net::RV` has 18 classes: `cRVInterface`, `cRVInterfaceImplementation`, `cRVUser`/`cRVUser_PC`, `cRVOnlineRecords`, `cMatchMaking_*` (five functions),
`cPlayers_PCPlayerLookup`, `cLeaderboards_QueryStatsByPIDs`/`ByRange`, `cCompetition_RegisterCompetitionEvent`, `cRVCompetitionGathering`,
`cRVGathering`, `cRVRecordsQueryResult(Row)`. They come from a source tree named in the binary:
`d:\builds\splitsecond\codebase\libs\net\rv\rv\ddl\cBPT_CRCDDL.cpp`.

**[obs]** The implementation's only constructor, `0x9fdf70`, has **one caller**, `0x872c40`, and that call is guarded by `cmp byte [0xd91d8c], 1`
(`0x872d93`). The flag has three references (that `cmp`, a `movzx` at `0x872e00` that passes it to `Init`, and a `cmp` at `0x874e69` in `0x874e40`, a second
function that stores the manager's vtable), **all reads**, and it lies in `.bss` (static value 0). With the interface absent, `0xa2a960` builds the online-records back end
itself (`0xa2f010`, a `0x1b0d0`-byte object) **[obs]**. Hence **[inf]**:

- the 18 `Net::RV` classes, and with them the **competition** registration, the five `cMatchMaking_*` functions and the RV leaderboard queries, are not reached in the shipped
  PC configuration; they belong to a build configuration that sets the flag (a console-derived back end);
- the PC online path is `cLive*` → `ATVGameSession` → Quazal clients, and the leaderboards would go through `cLiveOnlineRecords`. How that class writes
  and reads scores on PC is **[?]**.

"Competition" is present in the binary only as `Quazal::CompetitionClient` (library code, `CompetitionClient.cpp`) and the two `Net::RV` classes above; no
string or data file mentions a game-level competition mode **[obs]** (13 strings contain the word, all library or RTTI names).

---

## 6. Data and screens

### 6.1 The front end
**[obs]** The main-menu table at `0xd0fd00` has ten entries, in order: SEASON, QUICKPLAY, **ONLINE**, **LAN**, PROFILE, SPLIT_SCREEN, OPTIONS, CONTROLS,
EXTRAS, QUIT (each with a help text). The network screens are layers of the front-end map (`FE_online_play`, `FE_lobby` with `LobbyPodCamera`,
`FE_leaderboards`, `FE_OnlineProfileSelection`, `FE_PCFriendSelection`, `FE_PCInviteSelection`) and the files `fe_lobby_{billboard_3d,poster}.gfx`,
`fe_leaderboards_{billboard_3d,poster}.gfx`, `fe_onlineprofileselection.gfx` exist in the extracted data; **no** file for the friend and invite screens
exists **[obs]** (the layers are named in code and in `frontendmapv2.xml`; where their Flash comes from is **[?]**). A camera mode `OnlineIntro`
(`cameras/params/onlineintromode.params`) and two shots named `RaceOnlineShot1/2` belong to the online presentation.

### 6.2 Which game modes are online
**[obs]** `ui/logic/trackfiltration.xml` defines three play modes: **SinglePlayer** (QuickRace, TimeTrial, Nemesis, HelicopterSurvival,
HelicopterRevenge, Elimination), **MultiPlayer** (the online one: QuickRace, Nemesis, Elimination) and **SplitScreen** (the same three).

### 6.3 Leaderboards
**[obs]** `ui/network/leaderboard_def.xml` declares **40 leaderboards** (21 more are commented out, including an "OVERALL_TOTAL" aggregate), all `Type="BEST"`,
`Platform="ALL"`, 27 on `TIME` and 13 on `POINTS`. Each has a `RATING` column (reserved) and one `USER` column (`CARID`), and the three platform ids the file's
comment describes (`NPID`, `XLeaderboardID`, and the Rendez-Vous name) with no `RVID` attribute present in the live entries. Names follow
`<TRACK>_<SUB>_<MODE>`: QUICKRACE 11, TIMETRIAL 11, NEMESIS 4, NEMESISMULTI 4, HELICOPTERSURVIVAL 5, HELICOPTERREVENGE 5. Time trial and the helicopter modes
are single-player modes: **scores of single-player play were uploaded** **[inf]** (log lines: "No score uploaded as no leaderboard exists for this level/game
mode", "Leaderboard not available").

---

## 7. The `NetTemp/*` trap and the online tuning variables

### 7.1 What `NetTemp/*` is
Only two variables carry the prefix **[obs]**: `NetTemp/FixTickRate` (variable `0xd66b38`, in `.bss`, so 0, registered by `0xb67650` with the range 0..10)
and `NetTemp/TickRateMax` (variable `0xd199d8`, static value **10**, registered by `0xb72940`). They are the tick controls read in the frame loop `0x558880`
(chapter 3, §4). The name is a leftover of a networked design where the number of simulation ticks per frame had to be agreed; in the single-player
frame loop they set the cap of ticks and the override. **A port must keep them**, with those values, even if every network class is removed.

### 7.2 The families
Counting name strings **[obs]** gives the following families (not all are registered variables; some are file-system or UI paths):

| Prefix | Strings | Examples |
|---|---|---|
| `ATV/Online/` | 27 | `RaceEnd/Race End Countdown Length`, `…/Return To Lobby Countdown Length`, `Idle Kick Time`, `Enable Idle Kick`, `Voice/*` (6), `PerfMon/*` (8), `Race Form/*` (7) |
| `Online/` | 13 | `InGame/UpdateInterval`, `PerformanceTweaking/*` (3), `Emulation/*` (9: bandwidth, jitter, latency, drop probability, in and out) |
| `Network/VisualSmooth/` | 2 | `Use offset code`, `Offset scale` (the smoothing of remote cars) |
| `debug/room_manager/`, `debug/live_*`, `debug/AsyncNetIssues/`, `debug/room_state/`, `debug/lobby/` | 4 + 4 + 4 + 6 + 1 | fault injection: blacklist a room, refuse joins, hold up NetZ creation, make the host fail arbitration, force a lobby error |

Static values read from the registered variables **[obs]**:

| Variable | Value |
|---|---|
| Race End Countdown Length | 60 s |
| Return To Lobby Countdown Length | 30 s |
| Idle Message Time / Idle Kick Time | 15 s / 45 s; `Enable Idle Kick` is in `.bss`, so **off** |
| Race Form: worst / best | 99 / 1 (lower is better) |
| Race Form: points per player beaten / lost to | −1 / +1 |
| Race Form: cheat penalty points | 10 (start-on-disconnect and increment: `.bss`, 0) |
| In-game update interval | 0.2 s |
| Bundling: max size / max delay | −1 (no limit) / 75 |

*Race form* is a per-player online rating: each race adds a point for every opponent lost to and removes one for every opponent beaten, clamped to
1..99, with a penalty for disconnects ("Player has too many disconnects so adding cheat penalty") **[inf]**.

> **Period sidebar.** The online code speaks of another game. *[obs]* The namespace is `ATVNet`, the tuning paths start with `ATV/Online/`, and the manager
> logs "ATV Net Manager: …". *[ctx?]* The prefix looks inherited from an earlier all-terrain-vehicle racing title of the same code base. A second dating
> clue is the middleware: *[obs]* the Quazal copyright line reads 1998-2008, two years before the executable's link date of 2010-05-05
> ([`check_dating.py`](../../specs/checks/check_dating.py)).

---

## 8. The balance sheet when the servers are gone

| Item | Status | Mark |
|---|---|---|
| `cATVNetManager` object, mode NONE, the main-`Update` branch, the manager reads in the front end/HUD | **alive** (offline game depends on it) | [obs] |
| `NetTemp/FixTickRate`, `NetTemp/TickRateMax` | **alive** (frame loop) | [obs] |
| Online and LAN menu entries, error messages, lobby and leaderboard screens | alive as UI; the content behind them is not | [obs] / [inf] |
| Rendez-Vous login, account creation, matchmaking queries, friends, NAT traversal, invites, leaderboard read/write, ranked arbitration, TrueSkill-style score writes | **dead** without the service | [inf] |
| Voice chat (`cVoiceChatDOHandler`, `ATV/Online/Voice/*`) | the only `Net`/`ATVNet`/`SSNet` class whose vtable is **never stored** by any code: unconstructed | [obs] |
| `Net::RV` (18 classes), competition | dead in this configuration (flag never set) | [obs] flag, [inf] reach |
| The three dev/live environments | one reachable (live), two dead | [obs] |
| LAN play (NetZ discovery on the local network) | **unknown**: nothing needs the servers on paper, but the session layer starts from `PCLiveData` which logs into Rendez-Vous in its online branch | [?] |
| Network emulation (`Online/Emulation/*`), fault injection (`debug/*`), performance monitor (`ATV/Online/PerfMon/*`) | QA tooling, dead in a release session | [inf] |
| 61 of the 62 `Net`/`ATVNet`/`SSNet` classes that own a vtable have a constructor site; "constructed" does not mean "used offline" | note | [obs] |

---

## 9. For the port: keep, stub, leave behind

1. **Keep, exactly.** The two `NetTemp/` variables and their values (chapter 3). The offline branch of `Update`: a networked flag that is false because the
   manager's mode is NONE. The three multiplayer modes (QuickRace, Nemesis, Elimination) as data, and `trackfiltration.xml`/`leaderboard_def.xml` as parsed files.
2. **Stub, faithfully.** A `NetworkManager` with `mode() == None`, `is_networked() == false`, and the reads that the 193 callers make (room state, peer
   state, "online players", "in ranked mode") returning their idle values. The Online menu entry should show the original refusal messages
   (`TEXT_NOT_ALLOWED_ONLINE_NO_LIVE_CONNECTION` / `…CABLE_DISCONNECTED`) and the connection-lost pop-up, as the shipped game does when it cannot connect **[inf]**.
   The LAN entry needs a decision, to be recorded in the decision registry: refuse like Online (faithful to a build that cannot log in) or implement NetZ-free
   discovery (new work, option disabled by default).
3. **Leave behind, document.** Quazal NetZ and Rendez-Vous (414 classes, 855 KB of code). The ten DOs of §4.1 and the two state machines of §4.2 are the
   interface specification if a future version wants a replacement transport (a plain UDP relay with host migration); they are listed so that nothing
   has to be rediscovered, not as a task.
4. **Do not copy** the hard-coded credentials, the dev host names as defaults, or any Quazal code.
5. **Scores.** Keep the local leaderboard code path (scores of the 40 leaderboards) so single-player records still work; the upload is the part to drop.

---

## 10. What is not known yet
- **[?]** Which function calls `cATVNetManager::Update` each frame (the profiler zones `ATV Net Manager: Update`, `Check Quazal`, `NetController: …` are referenced
  from data, not from code); whether the call is in `Update` or in a controller object.
- **[?]** The exact mode-swap protocol (the values 2, 2, 2 of the three transition names; the label shared by the two swap states in `0xa2b1f0`).
- **[?]** Whether LAN play works in the shipped PC build, and what the LAN branch of `ATVGameSession` needs from Rendez-Vous (`0xa279c0`, `0xa288e0`).
- **[?]** How `cLiveOnlineRecords` reads and writes scores on PC, given that the RV interface is not created.
- **[?]** The wire format: the DDL-generated protocols were not decoded; the field lists of §4.1 come from strings only.
- **[?]** The behaviour and timeout when the login cannot succeed (§3.3), and the source of the Flash for the friend and invite screens.
- **[?]** The exact role of `cATVNetMessages` (UI command handler) in the error pop-up flow, and the 10 strings of `cNetworkMessageManager`'s error table
  (INVALID MESSAGE, BLOCKED USER, TIME OUT, … ROOM FULL, CONNECTION LOST, CABLE UNPLUGGED).
- **[?]** Whether anything else sets the flag `0xd91d8c` (a debugger, a patch, a command line parsed into raw memory): only code references were scanned.

## 10b. What the port did with it (phase 2)

Nothing in the port speaks to Quazal, as §9 recommended. The online side is present only as **stubs of the front-end**: the screens `FE_online_play` (`0x1b`, `cOnlinePlay`, constructor `0x478cc0`), `FE_lobby` (`0x2e`, `0x4764a0`) and
`FE_quick_match` (`0x31`, `0x474690`) are in the 22-row screen table of `ss-frontend` and locked against the constructors by `check_frontend.py`, but they lead nowhere ([`docs/47`](../47-frontend-settings.md) section 2.1; [`docs/49`](../49-career-and-saves.md) section 4).
**[obs]** The original profile keeps an `Online` node with the Rendez-Vous login (`RVLogin` is the profile name, the password empty) and the last race form; the port reads the node on import and does not use it. The `leaderboard` tables stored in the
profile's `SeasonMode/championship` node are **local** (the standings of the eight drivers of the season, computed by `0x775fe0` as the sum over episodes of a row of `championshipTable`, sorted by points at `0x7b03d0`),
which settles the first half of the scores question of §9 item 5: a single-player championship needs no network. Whether the 40 online leaderboards of §6.3 were written from single-player play stays **[?]**.
The front-end decision recorded for the port (items 2 and 3 of §9: refuse like Online, or implement a discovery) is not taken in code: the menu entry exists, the connection does not.

## 11. Checks that lock this chapter's numbers
[`specs/checks/check_network.py`](../../specs/checks/check_network.py): the RTTI census (414 / 56 / 5 / 2 / 1 and the 10 DOs), the imports (no `xlive`), the single
`InternetGetConnectedState` site, the vtable zone shares, the server table and its selector, the manager's references (378 / 193 and the split by area),
the constructor and bootstrap, the `Update` comparison, the four name tables (room, peer, mode, main menu), `0x870070`, the closed flag and the single
constructor caller, the `0xa2f010` fallback, the ten `X SESSION` strings, the LAN strings, the DDL file count, the vtable-store census, the zone arithmetic
(6,640 / 855,740), `leaderboard_def.xml`, `trackfiltration.xml`, the front-end Flash files, the tweak-variable families, the registered static values and the
registration of the two `NetTemp/` variables. The mode transitions (§2.2), the room-state edges (§4.2), the roles of the DOs and everything marked **[inf]** or
**[?]** have no check.

## 12. Mistakes made on the way
See `docs/mistakes.md` (entries for the supervisor to log): a class count that disagrees between documents (398 vs 414), a name table read as (name, value)
instead of (value, name), a string whose extracted address included a stray byte so that its cross-reference was missed (`pCATV/Online/…`), and a shared
scratch directory in which another agent overwrote a helper file.
