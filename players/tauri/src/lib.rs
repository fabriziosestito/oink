mod library;
mod story;

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::thread;

use library::{refuse_huge, Library, Shelf};
use serde::Serialize;
use story::Page;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::{FilePath, FsExt};

/// Counts the memory, so a script of a game cannot take all of it.
#[global_allocator]
static MEMORY: oink_core::memory::Counted = oink_core::memory::Counted;

type Job = Box<dyn FnOnce(&mut Library) + Send>;

struct LibraryThread(Mutex<Sender<Job>>);

impl LibraryThread {
    fn start(folder: PathBuf, saves: PathBuf) -> Self {
        let (sender, jobs) = channel::<Job>();
        // A script can need more than the usual stack of a thread.
        let player = thread::Builder::new().stack_size(16 * 1024 * 1024);
        let started = player.spawn(move || {
            let demo = include_str!(concat!(env!("OUT_DIR"), "/demo.oink"));
            let mut library = Library::new(folder, saves, demo);
            for job in jobs {
                let finished = panic::catch_unwind(AssertUnwindSafe(|| job(&mut library)));
                if finished.is_err() {
                    library.close();
                }
            }
        });
        started.expect("the thread of the game starts");
        Self(Mutex::new(sender))
    }

    fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&mut Library) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let stopped = || "The game stopped working. Return to the shelf.".to_owned();
        let (sender, answer) = channel();
        self.0
            .lock()
            .map_err(|_| stopped())?
            .send(Box::new(move |library| {
                let _ = sender.send(question(library));
            }))
            .map_err(|_| stopped())?;
        answer.recv().map_err(|_| stopped())?
    }
}

#[derive(Default)]
struct OpenedFiles(Mutex<Vec<FilePath>>);

#[tauri::command]
async fn shelf(library_thread: State<'_, LibraryThread>) -> Result<Shelf, String> {
    library_thread.ask(|library| Ok(library.shelf()))
}

#[tauri::command]
async fn open_game(library_thread: State<'_, LibraryThread>, id: String) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.open(&id, None)?;
        library.page()
    })
}

#[tauri::command]
async fn restart(library_thread: State<'_, LibraryThread>) -> Result<Page, String> {
    library_thread.ask(|library| {
        library.restart(None)?;
        library.page()
    })
}

#[tauri::command]
async fn choose(library_thread: State<'_, LibraryThread>, index: usize) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.play_and_autosave(|story| story.choose(index))?;
        library.page()
    })
}

#[tauri::command]
async fn use_item(library_thread: State<'_, LibraryThread>, id: String) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.play_and_autosave(|story| story.use_item(&id))?;
        library.page()
    })
}

#[tauri::command]
async fn cast_spell(library_thread: State<'_, LibraryThread>, id: String) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.play_and_autosave(|story| story.cast_spell(&id))?;
        library.page()
    })
}

#[tauri::command]
async fn extension_input(
    library_thread: State<'_, LibraryThread>,
    page: String,
    action: String,
) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.play_and_autosave(|story| story.extension_input(&page, &action))?;
        library.page()
    })
}

#[tauri::command]
async fn play_extension(
    library_thread: State<'_, LibraryThread>,
    action: String,
) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.play_and_autosave(|story| story.play_extension(&action))?;
        library.page()
    })
}

#[tauri::command]
async fn slots(library_thread: State<'_, LibraryThread>) -> Result<Vec<Option<String>>, String> {
    library_thread.ask(|library| library.slots())
}

#[tauri::command]
async fn save(library_thread: State<'_, LibraryThread>, slot: usize) -> Result<(), String> {
    library_thread.ask(move |library| library.save(slot))
}

#[tauri::command]
async fn load(library_thread: State<'_, LibraryThread>, slot: usize) -> Result<Page, String> {
    library_thread.ask(move |library| {
        library.load(slot)?;
        library.page()
    })
}

#[tauri::command]
async fn picture(
    library_thread: State<'_, LibraryThread>,
    name: String,
) -> Result<Response, String> {
    library_thread.ask(move |library| {
        let bytes = library.story()?.image(&name);
        bytes
            .map(|bytes| Response::new(bytes.to_vec()))
            .ok_or_else(|| format!("The game has no picture {name}."))
    })
}

#[tauri::command]
async fn import_game(app: AppHandle) -> Result<Option<String>, String> {
    let picker = app.dialog().file().add_filter("oink games", &["oink"]);
    match picker.blocking_pick_file() {
        Some(path) => import(&app, path).map(Some),
        None => Ok(None),
    }
}

#[derive(Default, Serialize)]
struct Imported {
    last: Option<String>,
    error: Option<String>,
}

#[tauri::command]
async fn take_opened(app: AppHandle) -> Result<Imported, String> {
    let files = match app.state::<OpenedFiles>().0.lock() {
        Ok(mut files) => std::mem::take(&mut *files),
        Err(_) => return Ok(Imported::default()),
    };
    let mut imported = Imported::default();
    for file in files {
        match import(&app, file) {
            Ok(id) => imported.last = Some(id),
            Err(error) => imported.error = imported.error.or(Some(error)),
        }
    }
    Ok(imported)
}

#[cfg(desktop)]
#[tauri::command]
async fn change_folder(app: AppHandle) -> Result<(), String> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(());
    };
    let folder = folder.into_path().map_err(|error| error.to_string())?;
    let setting = folder_setting(&app)?;
    setting
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(setting, folder.to_string_lossy().as_bytes()))
        .map_err(|error| format!("The folder choice does not save: {error}"))?;
    app.state::<LibraryThread>().ask(|library| {
        library.set_folder(folder);
        Ok(())
    })
}

#[cfg(desktop)]
#[tauri::command]
async fn show_folder(
    app: AppHandle,
    library_thread: State<'_, LibraryThread>,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let folder = library_thread.ask(|library| Ok(library.folder().display().to_string()))?;
    app.opener()
        .open_path(folder, None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn platform() -> &'static str {
    if cfg!(desktop) {
        "desktop"
    } else {
        std::env::consts::OS
    }
}

fn import(app: &AppHandle, path: FilePath) -> Result<String, String> {
    if let Ok(path) = path.clone().into_path() {
        refuse_huge(&path)?;
    }
    let bytes = app
        .fs()
        .read(path)
        .map_err(|error| format!("The file does not open: {error}"))?;
    app.state::<LibraryThread>()
        .ask(move |library| library.import(bytes))
}

fn receive(app: &AppHandle, path: FilePath) {
    if let Ok(mut files) = app.state::<OpenedFiles>().0.lock() {
        files.push(path);
    }
    let _ = app.emit("opened", ());
}

#[cfg(desktop)]
fn receive_arguments(
    app: &AppHandle,
    arguments: impl Iterator<Item = impl AsRef<Path>>,
    from: &Path,
) {
    for argument in arguments {
        let path = from.join(argument);
        if path.is_file() {
            receive(app, path.into());
        }
    }
}

fn folder_setting(app: &AppHandle) -> Result<PathBuf, String> {
    let config = app.path().app_config_dir();
    Ok(config
        .map_err(|error| error.to_string())?
        .join("library-folder.txt"))
}

/// On iOS this is the folder that the Files app shows.
fn games_folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    if cfg!(target_os = "ios") {
        return app.path().document_dir();
    }
    if cfg!(target_os = "android") {
        return Ok(app.path().app_data_dir()?.join("games"));
    }
    let chosen = folder_setting(app)
        .ok()
        .and_then(|setting| fs::read_to_string(setting).ok());
    if let Some(folder) = chosen.filter(|folder| !folder.trim().is_empty()) {
        return Ok(folder.into());
    }
    let documents = match app.path().document_dir() {
        Ok(documents) => documents,
        Err(_) => app.path().home_dir()?.join("Documents"),
    };
    Ok(documents.join("Oink"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(any(windows, target_os = "linux"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(
        |app, arguments, folder| {
            receive_arguments(app, arguments.iter().skip(1), Path::new(&folder));
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        },
    ));
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .manage(OpenedFiles::default())
        .setup(|app| {
            app.manage(LibraryThread::start(
                games_folder(app.handle())?,
                app.path().app_data_dir()?.join("saves"),
            ));
            #[cfg(desktop)]
            receive_arguments(app.handle(), std::env::args_os().skip(1), Path::new(""));
            Ok(())
        })
        .on_window_event(|window, event| {
            use tauri::{DragDropEvent, WindowEvent};
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                for path in paths {
                    receive(window.app_handle(), path.clone().into());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            shelf,
            open_game,
            restart,
            choose,
            use_item,
            cast_spell,
            extension_input,
            play_extension,
            slots,
            save,
            load,
            picture,
            import_game,
            take_opened,
            platform,
            version,
            #[cfg(desktop)]
            change_folder,
            #[cfg(desktop)]
            show_folder,
        ])
        .build(tauri::generate_context!())
        .expect("oink starts");
    app.run(|app, event| {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        if let tauri::RunEvent::Opened { urls } = event {
            for url in urls {
                receive(app, FilePath::Url(url));
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
        let _ = (app, event);
    });
}
