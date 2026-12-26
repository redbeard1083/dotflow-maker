//! Linux app-launcher integration for the AppImage: a menu entry + icon so
//! Dotflow Maker shows up in the launcher. (Flatpak, Windows and macOS installs
//! handle this themselves.)

use std::path::{Path, PathBuf};

use crate::{APP_ID, APP_NAME, ICON_PNG};

/// Names used by earlier test builds, cleaned up so the launcher doesn't show two entries.
const LEGACY_IDS: [&str; 1] = ["flowart"];

fn data_home() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

fn desktop_path() -> Option<PathBuf> {
    data_home().map(|d| d.join("applications").join(format!("{APP_ID}.desktop")))
}

/// The program to launch: the AppImage file itself when running from one.
fn launch_target() -> Option<PathBuf> {
    if let Some(a) = std::env::var_os("APPIMAGE").filter(|a| !a.is_empty()) {
        return Some(PathBuf::from(a));
    }
    std::env::current_exe().ok()
}

pub fn running_from_appimage() -> bool {
    std::env::var_os("APPIMAGE").is_some_and(|a| !a.is_empty())
}

/// Inside a Flatpak the launcher entry comes with the install, so the button is hidden.
pub fn managed_elsewhere() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}

fn desktop_entry(exec: &Path, icon: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={APP_NAME}\n\
         GenericName=Color-by-letter maker\n\
         Comment=Turn a picture into a flowing color-by-letter sheet for markers\n\
         Exec=\"{}\" %f\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Graphics;2DGraphics;\n\
         Keywords=flow art;dot art;coloring;markers;color by letter;\n\
         MimeType=image/png;image/jpeg;image/webp;image/bmp;image/gif;\n\
         StartupWMClass={APP_ID}\n",
        exec.display(),
        icon.display()
    )
}

/// Is the launcher entry present and pointing at this copy of the program?
pub fn is_installed() -> bool {
    let (Some(p), Some(exe)) = (desktop_path(), launch_target()) else {
        return false;
    };
    std::fs::read_to_string(p)
        .map(|s| s.contains(&format!("Exec=\"{}\"", exe.display())))
        .unwrap_or(false)
}

/// Remove launcher entries this app wrote under its old test name.
fn remove_legacy(data: &Path) {
    for id in LEGACY_IDS {
        let entry = data.join("applications").join(format!("{id}.desktop"));
        let ours = std::fs::read_to_string(&entry)
            .map(|s| s.contains("Name=FlowArt") && s.contains("StartupWMClass=flowart"))
            .unwrap_or(false);
        if ours {
            let _ = std::fs::remove_file(entry);
        }
    }
}

/// Write the launcher entry and icon. Returns a short message for the person.
pub fn install() -> Result<String, String> {
    let data = data_home().ok_or("Couldn't find your home folder")?;
    let exe = launch_target().ok_or(format!("Couldn't find where {APP_NAME} is"))?;
    remove_legacy(&data);
    let icon_dir = data.join("icons/hicolor/256x256/apps");
    std::fs::create_dir_all(&icon_dir).map_err(|e| e.to_string())?;
    let icon = icon_dir.join(format!("{APP_ID}.png"));
    std::fs::write(&icon, ICON_PNG).map_err(|e| e.to_string())?;
    let apps = data.join("applications");
    std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let path = apps.join(format!("{APP_ID}.desktop"));
    std::fs::write(&path, desktop_entry(&exe, &icon)).map_err(|e| e.to_string())?;
    // ask the desktop to notice the new entry right away (harmless if missing)
    for tool in ["kbuildsycoca6", "kbuildsycoca5", "update-desktop-database"] {
        let mut cmd = std::process::Command::new(tool);
        if tool == "update-desktop-database" {
            cmd.arg(&apps);
        }
        let _ = cmd
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    Ok(format!("{APP_NAME} is now in your app launcher"))
}

pub fn uninstall() -> Result<String, String> {
    if let Some(p) = desktop_path() {
        if p.exists() {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
        }
    }
    Ok(format!("Removed {APP_NAME} from your app launcher"))
}
