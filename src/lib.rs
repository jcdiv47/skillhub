//! SkillHub: install agent skills once, in one place, and link them where agents read them.
//!
//! `core` is the hub without UI (plain Rust, tested as such); `store` is the app's state and
//! commands; `ui` is the app's component library; `shell` and `pages` are the window.

pub mod core;
pub mod pages;
pub mod shell;
pub mod store;
pub mod ui;

use std::path::PathBuf;

use nsh_core::prelude::*;

use crate::core::Places;

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("skillhub/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[derive(Clone, PartialEq, Props)]
pub struct AppProps {
    /// The home folder to read agents' folders from; `SKILLHUB_USER_HOME` or `HOME` without it.
    pub home: Prop<Option<SharedString>>,
    /// The hub's folder; `SKILLHUB_HOME` or `.skillhub` in the home folder without it.
    pub hub: Prop<Option<SharedString>>,
}

/// The app's root: its one window.
#[component]
pub fn App(props: AppProps) -> impl IntoElement {
    let mut places = Places::from_env();
    if let Some(home) = props.home.get_untracked() {
        places.home = PathBuf::from(home.as_ref());
    }
    if let Some(hub) = props.hub.get_untracked() {
        places.hub = PathBuf::from(hub.as_ref());
    }
    store::start(places);
    shell::shell()
}
