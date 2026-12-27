// Sem janela de console no build de release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appmode;
mod cable;
mod commands;
mod config;
mod desktop;
mod dsp;
mod dsp_commands;
mod library;
mod logbook;
mod player;
mod procjob;
mod route;
mod spotify;
mod vis;

use std::sync::Mutex;

pub struct AppState {
    pub config: Mutex<config::Config>,
    pub spotify: spotify::Spotify,
    pub dsp: dsp::Dsp,
    /// device_id do Web Playback SDK (None enquanto o player não está pronto).
    pub device_id: Mutex<Option<String>>,
    pub edge: Mutex<Option<player::Edge>>,
    pub sound: player::Sound,
    pub desktop: desktop::Desktop,
    pub vis: vis::Vis,
}

impl AppState {
    pub fn client_id(&self) -> Option<String> {
        self.config.lock().unwrap().client_id.clone()
    }
}

fn main() {
    logbook::catch_panics();
    config::migrate_from_spotron();
    let state = AppState {
        config: Mutex::new(config::load_config()),
        spotify: spotify::Spotify::new(),
        dsp: dsp::Dsp::new(),
        device_id: Mutex::new(None),
        edge: Mutex::new(None),
        sound: Default::default(),
        desktop: Default::default(),
        vis: Default::default(),
    };

    tauri::Builder::default()
        // Tem de ser o primeiro: abrir de novo só avisa o que já está aberto e encerra aqui.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| desktop::second_instance(app, &args)))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().arg(desktop::HIDDEN).app_name("Sintron").build())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(|app| {
            // Pediram para encerrar e não havia nenhum aberto.
            if std::env::args().any(|a| a == desktop::QUIT) {
                std::process::exit(0);
            }
            let handle = app.handle().clone();
            logbook::start(handle.clone());
            player::start_server(handle.clone());
            dsp::start(handle.clone());
            player::supervise(handle.clone());
            appmode::start(handle.clone());
            desktop::start(&handle)?;
            use tauri::Manager;
            let st = handle.state::<AppState>();
            let app2 = handle.clone();
            st.spotify.on_expired(move || {
                // Noutra thread: quem descobriu pode ser a própria página do player, esperando a resposta.
                let app = app2.clone();
                std::thread::spawn(move || commands::session_expired(&app));
            });
            if st.client_id().is_some() && st.spotify.logged_in() && !appmode::on(&handle) {
                if let Err(e) = player::ensure_edge(&handle) {
                    player::log_line(&handle, &format!("Edge: {e}"));
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if desktop::hide_on_close(window) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_status,
            appmode::app_cover,
            logbook::ui_alive,
            logbook::log_ui,
            logbook::open_log,
            commands::set_client_id,
            commands::set_app_mode,
            commands::copied_client_id,
            commands::open_spotify_dashboard,
            commands::login,
            commands::logout,
            commands::play_uri,
            commands::transfer_here,
            commands::open_lyrics,
            commands::open_spotify_app,
            commands::pause,
            commands::resume,
            commands::next,
            commands::prev,
            commands::seek,
            commands::set_volume,
            desktop::desktop_get,
            desktop::desktop_set,
            desktop::desktop_recording,
            library::lib_profile,
            library::lib_search,
            library::lib_playlists,
            library::lib_liked,
            library::lib_albums,
            library::lib_playlist_items,
            library::lib_album,
            library::lib_artist,
            library::lib_artist_albums,
            library::lib_artist_songs,
            library::lib_recent,
            library::lib_top,
            library::lib_queue,
            library::lib_are_liked,
            library::lib_set_liked,
            library::play_context,
            library::play_tracks,
            library::queue_add,
            library::set_shuffle,
            library::set_repeat,
            dsp_commands::dsp_get,
            dsp_commands::dsp_set_preset,
            dsp_commands::dsp_set_enabled,
            dsp_commands::dsp_status,
            dsp_commands::dsp_set_volume,
            dsp_commands::audio_outputs,
            dsp_commands::set_audio_output,
            dsp_commands::autoeq_parse,
            dsp_commands::race_info,
            dsp_commands::preset_list,
            dsp_commands::preset_save,
            dsp_commands::preset_flat,
            dsp_commands::preset_load,
            dsp_commands::preset_delete,
            dsp_commands::open_volume_mixer,
            dsp_commands::cable_installed,
            dsp_commands::install_cable,
            dsp_commands::open_cable_site,
            vis::visualizer,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Sintron")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                logbook::write("app", "Sintron fechado");
                route::close();
                if appmode::on(app) {
                    route::SPOTIFY.restore(&route::spotify_pids());
                }
                player::stop_edge(app);
                app.state::<AppState>().dsp.shutdown();
            }
        });
}
