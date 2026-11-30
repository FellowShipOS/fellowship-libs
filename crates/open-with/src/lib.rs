//! Open With: the apps that say they open a type and which one opens it by
//! default, shared by Strider and Westlight. GIO keeps the list and the
//! defaults (`mimeapps.list`), so the GTK file dialogs and other file
//! managers agree with both.

use std::cell::RefCell;
use std::collections::HashMap;

use gio::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The desktop file's id: `ristretto.desktop`.
    pub id: String,
    pub name: String,
    pub icon: Vec<String>,
}

fn app(info: &gio::AppInfo) -> Option<App> {
    let id = info.id()?.to_string();
    let icon = match info.icon() {
        Some(i) => match i.downcast::<gio::ThemedIcon>() {
            Ok(t) => t.names().iter().map(|n| n.to_string()).collect(),
            Err(i) => i.downcast::<gio::FileIcon>().ok().and_then(|f| f.file().path()).map(|p| vec![p.to_string_lossy().into_owned()]).unwrap_or_default(),
        },
        None => Vec::new(),
    };
    let mut icon = icon;
    icon.push("application-x-executable".into());
    Some(App { id, name: info.display_name().to_string(), icon })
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
    let mut list: Vec<App> = gio::AppInfo::all().iter().filter(|a| a.should_show()).filter_map(app).collect();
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
