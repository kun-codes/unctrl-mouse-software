use crate::mouse::protocol::{
    Charging, DPI_MAX, DPI_MIN, DPI_STEP, POLL_RATES_HZ, Status, Transport,
};
use crate::mouse::session::{self, SharedMouse};
use crate::mouse::store::{self, LiftOffDistance, Settings};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

slint::include_modules!();

type SharedState = Arc<Mutex<AppState>>;

#[derive(Clone, PartialEq)]
struct StagedState {
    settings: Settings,
    poll_rate: u32,
    stage: u32,
}

#[derive(Default)]
struct AppState {
    staged: Option<StagedState>,
    saved: Option<StagedState>,
}

enum Mutation {
    Poll(u32),
    Lift(LiftOffDistance),
    Sync(bool),
    Jitter(bool),
    Sleep(bool),
    Level(usize, u32),
    Stage(u32),
}

fn poll_of(index: i32) -> u32 {
    POLL_RATES_HZ
        .get(index.max(0) as usize)
        .copied()
        .unwrap_or(1000)
}

fn poll_index_of(rate: u32) -> usize {
    POLL_RATES_HZ
        .iter()
        .position(|&existing| existing == rate)
        .unwrap_or(POLL_RATES_HZ.len() - 1)
}

fn rebuild_levels(window: &MainWindow, staged: &StagedState, saved: &StagedState) {
    let rows: Vec<LevelRow> = staged
        .settings
        .dpi_stages
        .iter()
        .enumerate()
        .map(|(index, &dpi)| LevelRow {
            idx: index as i32 + 1,
            value: dpi as f32,
            saved_value: saved.settings.dpi_stages[index] as f32,
        })
        .collect();
    window.set_levels(ModelRc::new(VecModel::from(rows)));
}

fn rebuild_staged(window: &MainWindow, state: &SharedState) {
    let (staged, saved) = {
        let state = state.lock().unwrap();
        (state.staged.clone(), state.saved.clone())
    };
    if let (Some(staged), Some(saved)) = (staged, saved) {
        rebuild_levels(window, &staged, &saved);
    }
}

fn show_live_status(window: &MainWindow, status: &Status) {
    window.set_battery(SharedString::from(format!(
        "{}%",
        status.battery_percentage
    )));
    window.set_charging(SharedString::from(match status.charging() {
        Charging::Yes => "yes",
        Charging::Full => "full",
        Charging::Unavailable => "unavailable",
    }));
    window.set_connection(SharedString::from(match status.transport {
        Transport::Wired => "wired",
        Transport::Wireless => "2.4G dongle",
    }));
    window.set_connected(true);
}

fn update_edited(window: &MainWindow, staged: &StagedState, saved: &StagedState) {
    window.set_dirty(staged != saved);
    window.set_poll_edited(staged.poll_rate != saved.poll_rate);
    window.set_lift_edited(staged.settings.lift_off_distance != saved.settings.lift_off_distance);
    window.set_sync_edited(staged.settings.motion_sync != saved.settings.motion_sync);
    window.set_jitter_edited(staged.settings.jitter != saved.settings.jitter);
    window.set_sleep_edited(staged.settings.deep_sleep != saved.settings.deep_sleep);
}

fn begin_busy(handle: &MainWindow, reason: &str) {
    handle.set_busy(true);
    handle.set_busy_reason(SharedString::from(reason));
    handle.set_status_line(SharedString::from(""));
}

fn clear_edited(window: &MainWindow) {
    window.set_dirty(false);
    window.set_poll_edited(false);
    window.set_lift_edited(false);
    window.set_sync_edited(false);
    window.set_jitter_edited(false);
    window.set_sleep_edited(false);
}

fn init_from_device(window: &MainWindow, staged: &StagedState) {
    window.set_stage_index((staged.stage as i32).clamp(0, 5));
    window.set_poll_index(poll_index_of(staged.poll_rate) as i32);
    window.set_lift_index(match staged.settings.lift_off_distance {
        LiftOffDistance::MM1 => 0,
        LiftOffDistance::MM2 => 1,
    });
    window.set_sync_checked(staged.settings.motion_sync);
    window.set_jitter_checked(staged.settings.jitter);
    window.set_sleep_checked(staged.settings.deep_sleep);
    rebuild_levels(window, staged, staged);
    clear_edited(window);
}

fn stage_mutation(window: &MainWindow, state: &SharedState, mutation: Mutation) {
    let mut state = state.lock().unwrap();
    let Some(staged) = state.staged.as_mut() else {
        return;
    };
    match mutation {
        Mutation::Poll(rate) => staged.poll_rate = rate,
        Mutation::Lift(lift) => staged.settings.lift_off_distance = lift,
        Mutation::Sync(value) => staged.settings.motion_sync = value,
        Mutation::Jitter(value) => staged.settings.jitter = value,
        Mutation::Sleep(value) => staged.settings.deep_sleep = value,
        Mutation::Level(index, value) => staged.settings.dpi_stages[index] = value,
        Mutation::Stage(stage) => staged.stage = stage,
    }
    if let Some(saved) = state.saved.clone() {
        let staged = state.staged.clone().unwrap();
        update_edited(window, &staged, &saved);
    }
}

fn stage_mutation_if_idle(
    window: &slint::Weak<MainWindow>,
    state: &SharedState,
    mutation: Mutation,
) {
    let window = window.upgrade().unwrap();
    if window.get_busy() {
        return;
    }
    stage_mutation(&window, state, mutation);
}

fn start_session(window: slint::Weak<MainWindow>, mouse: SharedMouse, state: SharedState) {
    start_session_mode(window, mouse, state, false)
}

fn start_session_mode(
    window: slint::Weak<MainWindow>,
    mouse: SharedMouse,
    state: SharedState,
    silent: bool,
) {
    let handle = window.upgrade().unwrap();
    if !silent {
        begin_busy(&handle, "reading the mouse…");
    }

    std::thread::spawn(move || {
        let outcome = session::refresh(&mouse).map_err(|error| error.to_string());

        let _ = slint::invoke_from_event_loop(move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            window.set_busy(false);
            match outcome {
                Ok(status) => {
                    show_live_status(&window, &status);
                    let mut restaged = None;
                    {
                        let mut state = state.lock().unwrap();
                        let dirty = state.staged.is_some() && state.staged != state.saved;
                        if !dirty {
                            let staged = StagedState {
                                settings: store::load_settings().unwrap_or_default(),
                                poll_rate: status.polling_rate,
                                stage: status.dpi_stage as u32,
                            };
                            state.saved = Some(staged.clone());
                            state.staged = Some(staged.clone());
                            restaged = Some(staged);
                        }
                    }
                    match restaged {
                        Some(staged) => init_from_device(&window, &staged),
                        None => {
                            rebuild_staged(&window, &state);
                        }
                    }
                    window.set_status_line(SharedString::from(""));
                }
                Err(_) if !silent => {
                    window.set_connected(false);
                    window.set_battery(SharedString::from("—"));
                    rebuild_staged(&window, &state);
                    window.set_status_line(SharedString::from(
                        "mouse not found (unplug and replug the dongle)",
                    ));
                }
                Err(_) => {}
            }
        });
    });
}

fn start_apply(window: slint::Weak<MainWindow>, mouse: SharedMouse, state: SharedState) {
    let applied = {
        let state = state.lock().unwrap();
        match &state.staged {
            Some(staged) => staged.clone(),
            None => return,
        }
    };

    let handle = window.upgrade().unwrap();
    begin_busy(&handle, "applying to the mouse…");

    std::thread::spawn(move || {
        let outcome = session::apply(
            &mouse,
            &applied.settings,
            applied.stage as u8,
            applied.poll_rate,
        )
        .map_err(|error| error.to_string());

        let _ = slint::invoke_from_event_loop(move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            window.set_busy(false);
            match outcome {
                Ok(status) => {
                    {
                        let mut state = state.lock().unwrap();
                        state.saved = Some(applied.clone());
                        state.staged = Some(applied.clone());
                    }
                    show_live_status(&window, &status);
                    init_from_device(&window, &applied);
                }
                Err(error) => {
                    window.set_status_line(SharedString::from(error));
                }
            }
        });
    });
}

fn wire_callbacks(window: slint::Weak<MainWindow>, mouse: SharedMouse, state: SharedState) {
    let handle = window.upgrade().unwrap();

    handle.on_refresh({
        let window = window.clone();
        let mouse = Arc::clone(&mouse);
        let state = Arc::clone(&state);
        move || {
            start_session(window.clone(), Arc::clone(&mouse), Arc::clone(&state));
        }
    });

    handle.on_cancel({
        let window = window.clone();
        let state = Arc::clone(&state);
        move || {
            let handle = window.upgrade().unwrap();
            if handle.get_busy() {
                return;
            }
            let saved = state.lock().unwrap().saved.clone();
            if let Some(saved) = saved {
                state.lock().unwrap().staged = Some(saved.clone());
                init_from_device(&handle, &saved);
                handle.set_status_line(SharedString::from(""));
            }
        }
    });

    handle.on_apply({
        let window = window.clone();
        let mouse = Arc::clone(&mouse);
        let state = Arc::clone(&state);
        move || {
            start_apply(window.clone(), Arc::clone(&mouse), Arc::clone(&state));
        }
    });

    handle.on_poll_changed({
        let window = window.clone();
        let state = Arc::clone(&state);
        move |index| {
            stage_mutation_if_idle(&window, &state, Mutation::Poll(poll_of(index)));
        }
    });

    handle.on_lift_changed({
        let window = window.clone();
        let state = Arc::clone(&state);
        move |index| {
            let lift = if index == 1 {
                LiftOffDistance::MM2
            } else {
                LiftOffDistance::MM1
            };
            stage_mutation_if_idle(&window, &state, Mutation::Lift(lift));
        }
    });

    handle.on_switch_changed({
        let window = window.clone();
        let state = Arc::clone(&state);
        move |kind, checked| {
            let mutation = match kind {
                0 => Mutation::Sync(checked),
                1 => Mutation::Jitter(checked),
                _ => Mutation::Sleep(checked),
            };
            stage_mutation_if_idle(&window, &state, mutation);
        }
    });

    handle.on_level_chosen({
        let window = window.clone();
        let state = Arc::clone(&state);
        move |level| {
            stage_mutation_if_idle(&window, &state, Mutation::Stage(level as u32));
        }
    });

    handle.on_level_changed({
        let window = window.clone();
        let state = Arc::clone(&state);
        move |level, raw| {
            let value = (raw as u32 / DPI_STEP * DPI_STEP).clamp(DPI_MIN, DPI_MAX);
            stage_mutation_if_idle(&window, &state, Mutation::Level(level as usize, value));
        }
    });
}

/// Watches udev for the mouse (dongle and wired) being plugged/unplugged and
/// refreshes the connection state and the refresh flow reopens the device itself.
fn watch_connect_events(window: slint::Weak<MainWindow>, mouse: SharedMouse, state: SharedState) {
    std::thread::spawn(move || {
        let Ok(socket) = udev::MonitorBuilder::new()
            .and_then(|builder| {
                builder
                    .match_subsystem("hidraw")
                    .and_then(|builder| builder.listen())
            })
            .map_err(|error| error.to_string())
        else {
            eprintln!("[gui] udev monitor unavailable: device plug events disabled");
            return;
        };
        let mut last_refresh = Instant::now() - Duration::from_secs(60);
        loop {
            for event in socket.iter() {
                let matching = session::devpath_matches(event.devpath());
                if matching && last_refresh.elapsed() >= Duration::from_secs(1) {
                    last_refresh = Instant::now();
                    let window = window.clone();
                    let mouse = Arc::clone(&mouse);
                    let state = Arc::clone(&state);
                    let _ = slint::invoke_from_event_loop(move || {
                        start_session(window, mouse, state);
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Keeps live status (battery, charging, connection mode, device stage) fresh without ui churn
fn watchdog(window: slint::Weak<MainWindow>, mouse: SharedMouse, state: SharedState) {
    let timer = Rc::new(slint::Timer::default());
    let timer_ref = Rc::clone(&timer);
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(5000),
        move || {
            start_session_mode(window.clone(), Arc::clone(&mouse), Arc::clone(&state), true);
        },
    );
    std::mem::forget(timer_ref);
}

pub fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    window.set_status_line(SharedString::from("connecting…"));
    window.show()?;

    let mouse = Arc::new(Mutex::new(session::Slots::default()));
    let state = Arc::new(Mutex::new(AppState::default()));
    wire_callbacks(window.as_weak(), Arc::clone(&mouse), Arc::clone(&state));
    start_session(window.as_weak(), Arc::clone(&mouse), Arc::clone(&state));
    watch_connect_events(window.as_weak(), Arc::clone(&mouse), Arc::clone(&state));
    watchdog(window.as_weak(), mouse, state);

    window.run()
}
