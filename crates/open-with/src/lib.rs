//! Open With: the apps that say they open a type and which one opens it by
//! default, shared by Strider and Westlight. GIO keeps the list and the
//! defaults (`mimeapps.list`), so the GTK file dialogs and other file
//! managers agree with both.
//!
//! An icon chosen for an app in Settings → Icons → App icons
//! (`fellowship_theme::icons::app_icons`) comes before the app's own.

use std::cell::RefCell;
use std::collections::HashMap;

use fellowship_theme::icons::app_icons::{self, AppIcons};
use gio::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The desktop file's id: `ristretto.desktop`.
    pub id: String,
    pub name: String,
    pub icon: Vec<String>,
}

fn app(info: &gio::AppInfo, chosen: &AppIcons) -> Option<App> {
    let id = info.id()?.to_string();
    let icon = match info.icon() {
        Some(i) => match i.downcast::<gio::ThemedIcon>() {
            Ok(t) => t.names().iter().map(|n| n.to_string()).collect(),
            Err(i) => i.downcast::<gio::FileIcon>().ok().and_then(|f| f.file().path()).map(|p| vec![p.to_string_lossy().into_owned()]).unwrap_or_default(),
        },
        None => Vec::new(),
    };
    Some(with_chosen(App { id, name: info.display_name().to_string(), icon }, chosen))
}

/// The app's chosen icon first, then its own, then a plain one.
fn with_chosen(mut app: App, chosen: &AppIcons) -> App {
    if let Some(mine) = chosen.get(&app.id) {
        app.icon.insert(0, mine.to_string());
    }
    app.icon.push("application-x-executable".into());
    app
}

/// For one type: its default app first, then the others that open it.
#[derive(Debug, Clone, Default)]
pub struct ForType {
    pub default: Option<App>,
    pub others: Vec<App>,
}

/// The menus are drawn often; GIO is asked once per type until Reload.
#[derive(Default)]
pub struct Cache(RefCell<HashMap<String, ForType>>);

impl Cache {
    pub fn for_type(&self, mime: &str) -> ForType {
        if let Some(found) = self.0.borrow().get(mime) {
            return found.clone();
        }
        let chosen = app_icons::load();
        let app = |info: &gio::AppInfo| app(info, &chosen);
        let default = gio::AppInfo::default_for_type(mime, false).as_ref().and_then(app);
        let mut others: Vec<App> = gio::AppInfo::recommended_for_type(mime).iter().filter_map(app).collect();
        for extra in gio::AppInfo::all_for_type(mime).iter().filter_map(app) {
            if !others.contains(&extra) {
                others.push(extra);
            }
        }
        others.retain(|a| Some(a) != default.as_ref());
        let found = ForType { default, others };
        self.0.borrow_mut().insert(mime.to_string(), found.clone());
        found
    }

    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// Every app a person would see in a launcher, by name.
pub fn all() -> Vec<App> {
    let chosen = app_icons::load();
    let mut list: Vec<App> = gio::AppInfo::all().iter().filter(|a| a.should_show()).filter_map(|a| app(a, &chosen)).collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    list.dedup_by(|a, b| a.id == b.id);
    list
}

/// Make an app the one that opens a type.
pub fn set_default(id: &str, mime: &str) -> Result<(), String> {
    let info = gio::DesktopAppInfo::new(id).ok_or_else(|| format!("The app \u{201c}{id}\u{201d} isn\u{2019}t installed any more."))?;
    info.set_as_default_for_type(mime).map_err(|e| e.message().to_string())
}

/// Open files in an app, by its desktop file id.
pub fn launch(id: &str, paths: &[std::path::PathBuf]) -> Result<(), String> {
    let info = gio::DesktopAppInfo::new(id).ok_or_else(|| format!("The app \u{201c}{id}\u{201d} isn\u{2019}t installed any more."))?;
    let files: Vec<gio::File> = paths.iter().map(gio::File::for_path).collect();
    info.launch(&files, None::<&gio::AppLaunchContext>).map_err(|e| format!("{} couldn\u{2019}t open it: {}", info.name(), e.message()))
}

/// The type GIO gives a file, by its name and, when that is unclear, its
/// first bytes: `image/jpeg`.
pub fn type_of(path: &std::path::Path) -> String {
    let data = std::fs::File::open(path)
        .ok()
        .and_then(|mut f| {
            use std::io::Read;
            let mut head = vec![0u8; 4096];
            let n = f.read(&mut head).ok()?;
            head.truncate(n);
            Some(head)
        })
        .unwrap_or_default();
    let (guess, _) = gio::content_type_guess(Some(path), &data);
    gio::content_type_get_mime_type(&guess).map(|m| m.to_string()).unwrap_or_else(|| guess.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_icon_comes_first() {
        let chosen = AppIcons::parse("vlc.desktop = /home/sam/.local/share/icons/fellowship-app-icons/vlc-1.png\n");
        let vlc = App { id: "vlc.desktop".into(), name: "VLC".into(), icon: vec!["vlc".into()] };
        assert_eq!(
            with_chosen(vlc, &chosen).icon,
            ["/home/sam/.local/share/icons/fellowship-app-icons/vlc-1.png", "vlc", "application-x-executable"]
        );
        let kate = App { id: "org.kde.kate.desktop".into(), name: "Kate".into(), icon: vec!["kate".into()] };
        assert_eq!(with_chosen(kate, &chosen).icon, ["kate", "application-x-executable"]);
    }
}
