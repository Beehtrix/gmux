//! Window actions and keyboard accelerators.
use super::*;

impl Ui {
    pub(super) fn install_actions(self: &Rc<Self>) {
        for (name, shortcuts) in [
            ("new-window", &["<Control><Shift>n"][..]),
            ("new", &["<Control><Shift>t"][..]),
            ("split-right", &["<Control><Shift>d"]),
            ("split-down", &["<Control><Shift>e"]),
            ("close", &[CLOSE_SHORTCUT]),
            ("close-empty-window", &[]),
            ("close-window", &[]),
            ("close-active-tab", &[]),
            ("select-all", &["<Control><Shift>a"]),
            ("copy", &["<Control><Shift>c"]),
            ("paste", &["<Control><Shift>v"]),
            ("find", &["<Control><Shift>f"]),
            ("clear-screen", &[]),
            ("previous-prompt", &["<Control><Shift>Up"]),
            ("next-prompt", &["<Control><Shift>Down"]),
            ("select-output", &[]),
            ("copy-output", &[]),
            ("sidebar", &["<Control><Shift>b"]),
            ("search-tabs", &[]),
            ("palette", &["<Control><Shift>p"]),
            ("main-menu", &["F10"]),
            ("next-tab", &["<Control>Tab", "<Control>Page_Down"]),
            ("previous-tab", &["<Control><Shift>Tab", "<Control>Page_Up"]),
            ("next-pane", &["<Control><Shift>Right"]),
            ("previous-pane", &["<Control><Shift>Left"]),
            ("zoom-in", ZOOM_IN_SHORTCUTS),
            ("zoom-out", &["<Control>minus"]),
            ("zoom-reset", &["<Control>0"]),
            ("preferences", &["<Control>comma"]),
            ("shortcuts", &["<Control><Shift>question"]),
            ("fullscreen", &["F11"]),
            ("quit", &["<Control><Shift>q"]),
            ("rename", &[]),
            ("reset-active-tab-name", &[]),
            ("about", &[]),
            ("new-workspace", &[]),
            ("manage-workspaces", &[]),
            ("manage-connections", &[]),
        ] {
            let state = match name {
                "sidebar" => Some(self.split.shows_sidebar()),
                "fullscreen" => Some(self.window.is_fullscreen()),
                _ => None,
            };
            let action = match state {
                Some(state) => gio::SimpleAction::new_stateful(name, None, &state.to_variant()),
                None => gio::SimpleAction::new(name, None),
            };
            if state.is_some() {
                let weak = Rc::downgrade(self);
                action.connect_change_state(move |_, value| {
                    if let (Some(ui), Some(enabled)) =
                        (weak.upgrade(), value.and_then(|value| value.get::<bool>()))
                    {
                        match name {
                            "sidebar" => ui.split.set_show_sidebar(enabled),
                            "fullscreen" if enabled => ui.window.fullscreen(),
                            "fullscreen" => ui.window.unfullscreen(),
                            _ => (),
                        }
                    }
                });
                let weak = action.downgrade();
                if name == "sidebar" {
                    self.split.connect_show_sidebar_notify(move |split| {
                        if let Some(action) = weak.upgrade() {
                            action.set_state(&split.shows_sidebar().to_variant());
                        }
                    });
                } else {
                    self.window.connect_fullscreened_notify(move |window| {
                        if let Some(action) = weak.upgrade() {
                            action.set_state(&window.is_fullscreen().to_variant());
                        }
                    });
                }
            }
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(ui) = weak.upgrade() {
                    ui.action(name);
                }
            });
            self.window.add_action(&action);
            self.app
                .set_accels_for_action(&format!("win.{name}"), shortcuts);
        }
        let empty_shortcuts = gtk::ShortcutController::new();
        empty_shortcuts.set_scope(gtk::ShortcutScope::Global);
        // The pane action is disabled on the empty page. Attach its fallback
        // here so it only participates while this page is mapped.
        empty_shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(CLOSE_SHORTCUT),
            Some(gtk::NamedAction::new("win.close-empty-window")),
        ));
        self.empty.add_controller(empty_shortcuts);
        let action = gio::SimpleAction::new_stateful(
            "workspace-filter",
            Some(glib::VariantTy::STRING),
            &"all".to_variant(),
        );
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, value| {
            if let (Some(ui), Some(filter)) = (weak.upgrade(), value.and_then(|v| v.str())) {
                let filter = match filter {
                    "all" => TabFilter::All,
                    id => match id.parse() {
                        Ok(id) => TabFilter::Workspace(id),
                        Err(_) => return,
                    },
                };
                ui.set_filter(filter);
            }
        });
        self.window.add_action(&action);
        let action =
            gio::SimpleAction::new("assign-tab", Some(&<(String, u64)>::static_variant_type()));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, value| {
            if let (Some(ui), Some((tab, workspace))) =
                (weak.upgrade(), value.and_then(|v| v.get::<(String, u64)>()))
                && let Ok(tab) = tab.parse()
            {
                ui.assign_tab(tab, (workspace != 0).then_some(workspace));
            }
        });
        self.window.add_action(&action);
        self.target_action("new-workspace-for-tab", Self::new_workspace_for_tab);
        self.target_action("rename-tab", Self::rename_tab);
        self.target_action("reset-name", Self::reset_tab_name);
        self.target_action("close-tab", Self::request_close_tab);
        self.target_action("new-tab-machine", Self::new_tab_on_machine);
    }

    fn target_action<T: std::str::FromStr + 'static>(
        self: &Rc<Self>,
        name: &str,
        run: fn(&Rc<Self>, T),
    ) {
        let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, value| {
            if let Some(ui) = weak.upgrade()
                && let Some(target) = value.and_then(|v| v.str()).and_then(|s| s.parse().ok())
            {
                run(&ui, target);
            }
        });
        self.window.add_action(&action);
    }

    pub(super) fn action(self: &Rc<Self>, name: &str) {
        if TAB_ACTIONS.contains(&name) && self.active.get().is_none() {
            return;
        }
        match name {
            "new-window" => {
                if let Some(owner) = self.owner.upgrade()
                    && let Err(error) = owner.create(None, None)
                {
                    self.message(&error.to_string());
                }
            }
            "new" => self.new_tab(),
            "new-workspace" => self.workspace_editor(None),
            "manage-workspaces" => self.manage_workspaces(),
            "manage-connections" => self.manage_connections(),
            "close-empty-window" if self.active.get().is_none() => self.window.close(),
            "close-window" => self.window.close(),
            "close-active-tab" => self.request_close_tab(self.active.get().unwrap()),
            "find" => {
                let show = !self.search.is_search_mode();
                self.search.set_search_mode(show);
                if show {
                    self.search_entry.grab_focus();
                }
            }
            "sidebar" => self.split.set_show_sidebar(!self.split.shows_sidebar()),
            "search-tabs" => {
                self.split.set_show_sidebar(true);
                self.sidebar_search.grab_focus();
            }
            "palette" => self.palette(),
            "main-menu" => {
                self.split.set_show_sidebar(true);
                self.sidebar_main_menu.popup();
            }
            "next-tab" | "previous-tab" => {
                let ids = self
                    .tabs
                    .borrow()
                    .iter()
                    .filter(|tab| self.tab_is_visible(tab))
                    .map(|w| w.id)
                    .collect::<Vec<_>>();
                if let Some(index) = ids.iter().position(|id| Some(*id) == self.active.get()) {
                    let next =
                        (index + if name == "next-tab" { 1 } else { ids.len() - 1 }) % ids.len();
                    self.switch(ids[next]);
                } else if let Some(id) = if name == "next-tab" {
                    ids.first()
                } else {
                    ids.last()
                } {
                    self.switch(*id);
                }
            }
            "next-pane" | "previous-pane" => {
                let (ids, active) = {
                    let list = self.tabs.borrow();
                    let w = list
                        .iter()
                        .find(|w| Some(w.id) == self.active.get())
                        .unwrap();
                    let ids = w.layout.borrow().ids();
                    (ids, w.active)
                };
                let index = ids.iter().position(|id| *id == active).unwrap();
                let next = (index
                    + if name == "next-pane" {
                        1
                    } else {
                        ids.len() - 1
                    })
                    % ids.len();
                self.jump_to_pane(ids[next]);
            }
            "preferences" => self.preferences(),
            "shortcuts" => self.shortcuts(),
            "rename" => self.rename_tab(self.active.get().unwrap()),
            "reset-active-tab-name" => self.reset_tab_name(self.active.get().unwrap()),
            "fullscreen" => {
                if self.window.is_fullscreen() {
                    self.window.unfullscreen();
                } else {
                    self.window.fullscreen();
                }
            }
            "quit" => self.request_quit(),
            "about" => self.about(),
            _ => {
                let Some(pane) = self.active_pane() else {
                    return;
                };
                match name {
                    "split-right" | "split-down" => self.split_pane(pane.id, name == "split-down"),
                    "close" => self.request_close(pane.id),
                    "select-all" => pane.select_all(),
                    "copy" => pane.copy(),
                    "paste" => pane.paste(),
                    "clear-screen" => pane.clear_screen(),
                    "previous-prompt" | "next-prompt" => pane.prompt(name == "previous-prompt"),
                    "select-output" | "copy-output" => {
                        pane.select_output(None, name == "copy-output")
                    }
                    "zoom-in" => pane.zoom(1.0),
                    "zoom-out" => pane.zoom(-1.0),
                    "zoom-reset" => pane.zoom(0.0),
                    _ => (),
                }
            }
        }
    }
    pub(super) fn reset_tab_name(self: &Rc<Self>, id: TabRef) {
        if !self
            .tabs
            .borrow()
            .iter()
            .any(|tab| tab.id == id && tab.custom_name)
        {
            return;
        }
        self.run_command(Command::Tab(TabCommand::ResetName { tab: id }));
    }
}

const CLOSE_SHORTCUT: &str = "<Control><Shift>w";

pub(super) const TAB_ACTIONS: &[&str] = &[
    "split-right",
    "split-down",
    "close",
    "close-active-tab",
    "select-all",
    "copy",
    "paste",
    "find",
    "clear-screen",
    "previous-prompt",
    "next-prompt",
    "select-output",
    "copy-output",
    "rename",
    "reset-active-tab-name",
    "next-tab",
    "previous-tab",
    "next-pane",
    "previous-pane",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
];
pub(super) const ZOOM_IN_SHORTCUTS: &[&str] = &["<Control>plus", "<Control>equal"];
