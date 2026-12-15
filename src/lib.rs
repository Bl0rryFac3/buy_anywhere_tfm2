//! Buy Anywhere for Teamfight Manager 2, Windows x64.
#[cfg(not(all(target_arch = "x86_64", target_os = "windows")))]
compile_error!("Use the Windows x86-64 target for Teamfight Manager 2.");
mod cell;
mod dialog;
mod native;
mod policy;
mod ui;

use mod_api_stable::*;
use policy::{Mode, Rules};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::*};
use std::sync::{Mutex, OnceLock};
const MODE_KEY: &str = "purchase_mode";
const HISTORY: &str = "set_history_v1";
const COMMAND: &str = "buy_anywhere.sync";
const NONE: u8 = 255;
static INSTALLED: OnceLock<bool> = OnceLock::new();
static NETWORK: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static MODE: AtomicU8 = AtomicU8::new(0);
static REQUEST: AtomicU8 = AtomicU8::new(NONE);
static PENDING: AtomicU8 = AtomicU8::new(NONE);
static SETS: Mutex<Option<Rules>> = Mutex::new(None);
static REV: AtomicU64 = AtomicU64::new(1);
static CLIENT_REV: AtomicU64 = AtomicU64::new(0);
thread_local! {static LAST: std::cell::Cell<(u64,u64,bool)>=const{std::cell::Cell::new((0,0,false))};}

fn log(note: impl FnOnce() -> String) {
    use std::io::Write;
    static DEBUG: OnceLock<bool> = OnceLock::new();
    static FILE: Mutex<()> = Mutex::new(());
    if *DEBUG.get_or_init(|| std::env::var("BUY_ANYWHERE_LOG").as_deref() == Ok("1")) {
        let _guard = FILE.lock();
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open("buy-anywhere.log")
        {
            let _ = writeln!(f, "{}", note());
        }
    }
}

fn configured(json: &str) -> bool {
    json.split_once("\"enabled_mods\"")
        .and_then(|(_, tail)| tail.split_once('['))
        .and_then(|(_, list)| list.split_once(']'))
        .is_some_and(|(mods, _)| mods.split(',').any(|id| id.trim() == "\"mlbb_items\""))
}
fn install() -> bool {
    if native::mlbb_loaded()
        || std::fs::read_to_string("config/game/mods.json").is_ok_and(|s| configured(&s))
    {
        log(|| "Inactive. MLBB Items owns the shop rule.".into());
        return false;
    }
    let ok = native::install();
    log(|| format!("TFM2 0.8.0 location rule installed={ok}"));
    ok
}
fn installed() -> bool {
    INSTALLED.get() == Some(&true)
}
fn selected() -> Mode {
    Mode::parse(MODE.load(Acquire)).unwrap_or(Mode::Fountain)
}
fn allow(seed: u64) -> bool {
    if !ACTIVE.load(Acquire) || seed == 0 || NETWORK.load(Acquire) {
        return false;
    }
    let rev = REV.load(Acquire);
    LAST.try_with(|cache| {
        let (generation, id, value) = cache.get();
        if rev == generation && id == seed {
            return value;
        }
        let result = SETS
            .lock()
            .ok()
            .is_some_and(|s| s.as_ref().is_some_and(|r| r.lookup(seed) == Mode::Anywhere));
        cache.set((rev, seed, result));
        result
    })
    .unwrap_or(false)
}

fn open_set(sim: &StableSim<'_>) {
    if !ACTIVE.load(Acquire) || NETWORK.load(Acquire) {
        return;
    }
    let Some(origin) = sim.sim_origin() else {
        return;
    };
    let seed = sim.seed();
    if !matches!(origin.kind, 1 | 2 | 4) || seed == 0 {
        return;
    }
    let Ok(mut lock) = SETS.lock() else {
        return;
    };
    let Some(rules) = lock.as_mut() else {
        return;
    };
    let chosen = rules.start(seed, selected(), origin.kind == 4);
    REV.fetch_add(1, AcqRel);
    drop(lock);
    log(|| {
        format!(
            "set seed={seed} origin={} mode={}",
            origin.kind,
            chosen.as_str()
        )
    });
}

struct Bridge;
impl StableMatchHook for Bridge {
    // The simulation origin is reliably populated after the opening tick.
    // All ten athletes are at their fountains during the opening tick.
    fn on_match_tick(&self, sim: &mut StableSim<'_>, _: u64) {
        if sim.tick() == 1 {
            open_set(sim);
        }
    }
}

fn restore(ctx: &StableServerCtx<'_>) {
    ACTIVE.store(false, Release);
    READY.store(false, Release);
    REQUEST.store(NONE, Release);
    PENDING.store(NONE, Release);
    let mode = Mode::from_save(ctx.save_get_string(MODE_KEY).as_deref());
    let bytes = ctx.save_get_bytes(HISTORY).unwrap_or_default();
    let Ok(mut lock) = SETS.lock() else { return };
    *lock = Some(Rules::decode(&bytes));
    let rev = REV.fetch_add(1, AcqRel) + 1;
    CLIENT_REV.store(rev, Release);
    MODE.store(mode as u8, Release);
    READY.store(true, Release);
    log(|| {
        format!(
            "server loaded mode={} history_bytes={}",
            mode.as_str(),
            bytes.len()
        )
    });
}

fn flush(ctx: &mut StableServerCtx<'_>) {
    if !ACTIVE.load(Acquire) || NETWORK.load(Acquire) {
        return;
    }
    if let Some(mode) = Mode::parse(PENDING.load(Acquire)) {
        if ctx.save_set_string(MODE_KEY, mode.as_str()) {
            let _ = PENDING.compare_exchange(mode as u8, NONE, AcqRel, Acquire);
            log(|| format!("server saved mode={}", mode.as_str()));
        }
    }
    let Ok(mut guard) = SETS.lock() else { return };
    if let Some(history) = guard.as_mut() {
        if history.changed && ctx.save_set_bytes(HISTORY, &history.encode()) {
            history.changed = false;
        }
    }
}
impl StableServerExtension for Bridge {
    fn on_server_start(&self, ctx: &mut StableServerCtx<'_>) {
        if installed() && !NETWORK.load(Acquire) {
            restore(ctx)
        }
    }
    fn before_management_tick(&self, ctx: &mut StableServerCtx<'_>) {
        flush(ctx)
    }
    fn handle_command(
        &self,
        ctx: &mut StableServerCtx<'_>,
        cmd: &StableCommand<'_>,
    ) -> CommandResultV1 {
        if cmd.command != COMMAND {
            return CommandResultV1::Pass;
        }
        flush(ctx);
        CommandResultV1::Handled
    }
}

fn network_state(prev: bool, scene: Option<SceneKindV1>) -> bool {
    match scene {
        Some(SceneKindV1::Room | SceneKindV1::Lobby) => true,
        Some(SceneKindV1::Title) => false,
        _ => prev,
    }
}
impl StableExtension for Bridge {
    fn on_init(&self, _: &mut StableClient<'_>) {
        INSTALLED.get_or_init(install);
    }
    fn post_update(&self, ctx: &mut StableClient<'_>, _: u64) {
        if !installed() {
            return;
        }
        let scene = ctx.scene_kind();
        let multiplayer = network_state(NETWORK.load(Acquire), scene);
        NETWORK.store(multiplayer, Release);
        let request = Mode::parse(REQUEST.swap(NONE, AcqRel));
        if multiplayer || scene != Some(SceneKindV1::InGame) {
            ACTIVE.store(false, Release);
            return;
        }
        let writable = ctx.save_can_write()
            && matches!(
                ctx.save_namespace_ready(),
                SaveNamespaceStatus::Ready { .. }
            );
        if !READY.load(Acquire) {
            return;
        }
        if writable && !ACTIVE.swap(true, AcqRel) {
            log(|| format!("career active mode={}", selected().as_str()));
        }
        let editable = writable && ctx.client_scene_kind() == Some(ClientSceneKindV1::Main);
        if let Some(mode) = request.filter(|m| editable && *m != selected()) {
            if ctx.save_set_string(MODE_KEY, mode.as_str()) {
                MODE.store(mode as u8, Release);
                PENDING.store(mode as u8, Release);
                log(|| format!("client selected mode={}", mode.as_str()));
                ctx.send_command(COMMAND, &[]);
            }
        }
        let rev = REV.load(Acquire);
        if writable && rev != CLIENT_REV.load(Acquire) {
            if let Some(bytes) = SETS.lock().ok().and_then(|g| g.as_ref().map(Rules::encode)) {
                if ctx.save_set_bytes(HISTORY, &bytes) {
                    CLIENT_REV.store(rev, Release);
                }
            }
        }
        ui::sync(ctx, selected(), editable);
    }
    fn on_end(&self) {
        ACTIVE.store(false, Release)
    }
}

fn supported(v: GameVersionV1) -> bool {
    (v.major, v.minor, v.patch) == (0, 8, 0)
}
fn init(host: &StableHost) -> StableMod {
    let mut reg = StableMod::new("buy_anywhere");
    if supported(host.game_version()) {
        reg.set_extension(Bridge);
        reg.set_server_extension(Bridge);
        reg.set_match_hook(Bridge);
    } else {
        log(|| "Inactive. Requires game 0.8.0.".into());
    }
    reg
}
declare_stable_mod!(init);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_version() {
        assert!(supported(GameVersionV1 {
            major: 0,
            minor: 8,
            patch: 0
        }));
        assert!(!supported(GameVersionV1 {
            major: 0,
            minor: 8,
            patch: 1
        }));
    }
    #[test]
    fn warnings_are_not_conflicts() {
        assert!(!configured(
            r#"{"enabled_mods":["riot_items_tfm2","buy_anywhere"],"accepted_code_mod_warnings":["mlbb_items"]}"#
        ));
    }
    #[test]
    fn conflict_both_orders() {
        for s in [
            r#"{"enabled_mods":["mlbb_items", "buy_anywhere"]}"#,
            r#"{"enabled_mods" : [ "buy_anywhere", "mlbb_items" ]}"#,
        ] {
            assert!(configured(s));
        }
    }
    #[test]
    fn block_multiplayer_until_title() {
        use SceneKindV1::*;
        for scene in [Room, Lobby] {
            let mut net = network_state(false, Some(scene));
            assert!(net);
            for next in [Some(Loading), None, Some(InGame)] {
                net = network_state(net, next);
                assert!(net)
            }
            assert!(!network_state(net, Some(Title)));
        }
    }
}
