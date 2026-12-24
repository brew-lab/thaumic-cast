//! The running apps whose sound can be captured.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use thaumic_core::capture::CastableApp;

// The rules of each system are plain Rust, so that they are tested on any.
#[cfg(any(target_os = "macos", test))]
mod audio_processes;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, test))]
mod rules;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub(crate) use audio_processes::AudioProcess;
#[cfg(target_os = "macos")]
pub(crate) use macos::{App, RunningApps};
#[cfg(windows)]
pub(crate) use windows::RunningApps;

/// `pid` and its ancestors. `known` tells the parent of a process and when it
/// was created. An ancestor counts only if it was created before its child: the
/// id of a parent that has exited can be another's by now. That also ends it,
/// whatever the ids say.
fn lineage(known: impl Fn(u32) -> Option<(u32, u64)>, pid: u32) -> impl Iterator<Item = u32> {
    std::iter::successors(Some(pid), move |pid| {
        let (parent, created) = known(*pid)?;
        (known(parent)?.1 < created).then_some(parent)
    })
}

/// Leaves its title only to an app that shares its name with another.
pub(crate) fn tell_apart(apps: Vec<(CastableApp, Option<String>)>) -> Vec<CastableApp> {
    let mut named: HashMap<String, usize> = HashMap::new();
    for (app, _) in &apps {
        *named.entry(app.name.clone()).or_default() += 1;
    }
    apps.into_iter()
        .map(|(app, title)| CastableApp {
            window_title: title.filter(|_| named[&app.name] > 1),
            ..app
        })
        .collect()
}

/// The apps being captured, whatever a system keeps of one: a capture keeps its
/// app, and is not in it any more once that is dropped.
pub(crate) struct Captured<T>(Arc<Mutex<Vec<Weak<T>>>>);

impl<T> Captured<T> {
    fn add(&self, app: &Arc<T>) {
        self.with(|list| list.push(Arc::downgrade(app)));
    }

    fn all(&self) -> Vec<Arc<T>> {
        self.with(|list| list.iter().filter_map(Weak::upgrade).collect())
    }

    fn with<R>(&self, then: impl FnOnce(&mut Vec<Weak<T>>) -> R) -> R {
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        list.retain(|app| app.strong_count() > 0);
        then(&mut list)
    }
}

impl<T> Default for Captured<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T> Clone for Captured<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// Names one running copy of an app. Its process id alone can be another's
/// later. One whose age may not be known cannot be opened either.
fn id(pid: u32, created: Option<u64>) -> String {
    format!("{pid}:{}", created.unwrap_or_default())
}

/// The process that an [`id`] names. Whether it is still the same copy shows
/// only its age.
fn pid_of(id: &str) -> Option<u32> {
    id.split(':').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_apps_that_share_a_name_get_a_title() {
        let app = |id: &str, name: &str| CastableApp {
            id: id.into(),
            remember_key: String::new(),
            name: name.into(),
            window_title: None,
            icon: None,
            blocked: false,
        };
        let apps = tell_apart(vec![
            (app("1", "Browser"), Some("News".into())),
            (app("2", "Player"), Some("Song".into())),
            (app("3", "Browser"), None),
        ]);
        let titles: Vec<_> = apps.iter().map(|app| app.window_title.as_deref()).collect();
        assert_eq!(titles, [Some("News"), None, None]);
    }

    #[test]
    fn an_app_is_captured_until_its_capture_is_dropped() {
        let captured = Captured::default();
        let (one, two) = (Arc::new(1), Arc::new(2));
        captured.add(&one);
        captured.clone().add(&two);
        assert_eq!(captured.all(), [Arc::clone(&one), Arc::clone(&two)]);
        drop(one);
        assert_eq!(captured.all(), [two]);
        assert_eq!(captured.all(), []);
    }

    #[test]
    fn an_id_names_its_process() {
        assert_eq!(pid_of(&id(12, Some(345))), Some(12));
        assert_ne!(id(12, Some(345)), id(12, None));
        assert_eq!(pid_of("x:1"), None);
        assert_eq!(pid_of(""), None);
    }
}
