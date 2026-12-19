use clap::ValueEnum;
use niri_ipc::state::EventStreamState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::{config::MiriConfig, niri_ipc_utils::get_focused_window};

pub struct ServiceState {
    pub previous_layout: Layout,
    pub current_layout: Layout,
    pub config: MiriConfig,
    pub first_niri_event_received: bool,
}

impl ServiceState {
    pub fn new(config: MiriConfig) -> Self {
        ServiceState {
            previous_layout: Layout::new(config.global.default_workspace_mode),
            current_layout: Layout::new(config.global.default_workspace_mode),
            config,
            first_niri_event_received: false,
        }
    }

    // sets workspace layout to scroll if there are already windows on the workspace. meant to be used on service start/restart
    pub fn initialize_workspace_modes(&mut self) {
        for workspace in self.previous_layout.workspaces.values_mut() {
            if workspace.windows.len() > 0 {
                workspace.mode = Mode::Scroll;
            }
        }
        for workspace in self.current_layout.workspaces.values_mut() {
            if workspace.windows.len() > 0 {
                workspace.mode = Mode::Scroll;
            }
        }
    }
}
#[derive(Debug)]
pub struct Layout {
    // TODO: make the key configurable to use (output, index) for people who want to assign the mode in this way
    pub workspaces: HashMap<u64, MiriWorkspace>,
    pub default_mode: Mode,
}

impl Layout {
    pub fn new(default_mode: Mode) -> Self {
        Layout {
            workspaces: HashMap::new(),
            default_mode,
        }
    }

    // None while no workspace is focused, e.g. when no output is connected
    pub fn get_focused_workspace(&self) -> Option<&MiriWorkspace> {
        self.workspaces.values().find(|workspace| workspace.is_focused)
    }

    pub fn get_focused_workspace_mut(&mut self) -> Option<&mut MiriWorkspace> {
        self.workspaces.values_mut().find(|workspace| workspace.is_focused)
    }

    // the workspace that holds the window, which is not necessarily the focused workspace
    pub fn get_window_workspace(&self, window_id: u64) -> Option<&MiriWorkspace> {
        self.workspaces
            .values()
            .find(|workspace| workspace.windows.iter().any(|window| window.id == window_id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
pub enum Mode {
    Scroll,
    Master,
}

impl Mode {
    pub fn cycle(&mut self) {
        *self = match *self {
            Mode::Scroll => Mode::Master,
            Mode::Master => Mode::Scroll,
        };
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Scroll => "scroll",
            Mode::Master => "master",
        }
    }
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Scroll
    }
}

#[derive(Debug)]
pub struct MiriWorkspace {
    pub id: u64,
    // None while no output is connected
    pub output: Option<String>,
    pub index: u8,
    pub is_focused: bool,
    pub is_active: bool,
    pub mode: Mode,
    pub windows: Vec<MiriWindow>,
}

impl MiriWorkspace {
    pub fn get_focused_window(&self) -> Option<&MiriWindow> {
        self.windows.iter().find(|window| window.is_focused)
    }

    // crazy bit shift function to find the number of columns in O(N) time
    pub fn get_workspace_column_count(&self) -> i32 {
        let mut seen_columns = 0u64;
        let mut column_count = 0;
        for window in self.windows.iter() {
            // dont count floating windows
            let Some(position) = window.position else {
                continue;
            };

            debug_assert!(position.0 < 64, "column index exceeds bitmask capacity");
            let column_bit = 1u64 << position.0;
            if seen_columns & column_bit == 0 {
                seen_columns |= column_bit;
                column_count += 1;
            }
        }
        column_count
    }
}

#[derive(Debug)]
pub struct MiriWindow {
    pub id: u64,
    pub position: Option<(usize, usize)>,
    pub is_focused: bool,
    pub is_floating: bool,
}

// TODO: this function really needs to be rethought
pub fn copy_event_state_to_layout(event_state: &EventStreamState, previous_layout: &Layout, layout: &mut Layout) {
    layout.workspaces.clear();
    let mut focused_workspace_id: Option<u64> = None;

    // FIXME: this big loop is unnecessary and does not catch the case where a window is focused but not assigned to a workspace (dragging a window)
    for workspace in event_state.workspaces.workspaces.values() {
        let key = workspace.id;

        let windows: Vec<MiriWindow> = event_state
            .windows
            .windows
            .values()
            .filter(|window| window.workspace_id == Some(workspace.id))
            .map(|window| MiriWindow {
                id: window.id,
                position: window.layout.pos_in_scrolling_layout,
                is_focused: window.is_focused,
                is_floating: window.is_floating,
            })
            .collect();

        let previous_mode = if let Some(previous_workspace) = previous_layout.workspaces.get(&workspace.id) {
            previous_workspace.mode
        } else {
            layout.default_mode
        };

        if workspace.is_focused {
            focused_workspace_id = Some(workspace.id);
        }

        let miri_workspace = MiriWorkspace {
            id: workspace.id,
            output: workspace.output.clone(),
            index: workspace.idx,
            is_focused: workspace.is_focused,
            is_active: workspace.is_active,
            mode: previous_mode,
            windows,
        };

        layout.workspaces.insert(key, miri_workspace);
    }

    // // while windows are being dragged around, event_state shows them as focused but assigned to no workspace
    // // for the purpose of our program, we want it to be assigned to the current focused workspace
    let focused_window_has_workspace = if let Some(focused_window) = get_focused_window(event_state) {
        focused_window.workspace_id.is_some()
    } else {
        false
    };

    if focused_window_has_workspace {
        // force the focused workspace to be where the currently focused window is
        for workspace in layout.workspaces.values_mut() {
            let has_focused_window = workspace.get_focused_window().is_some();

            if !has_focused_window && workspace.is_focused {
                workspace.is_focused = false;

                if Some(workspace.id) == focused_workspace_id {
                    focused_workspace_id = None;
                }
            }
            if has_focused_window && !workspace.is_focused {
                workspace.is_focused = true;
                focused_workspace_id = Some(workspace.id);
            }
        }

        // if we didnt have any focused window from the previous step, just set the focused workspace to the active workspace. FIXME: there can be multiple active workspaces at once with multiple monitors, so this is unpredictable
        if focused_workspace_id.is_none() {
            if let Some(active_workspace) = layout.workspaces.values_mut().find(|workspace| workspace.is_active) {
                active_workspace.is_focused = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use niri_ipc::{Window, WindowLayout, Workspace};

    use super::*;

    fn workspace(id: u64, output: Option<&str>, is_focused: bool) -> Workspace {
        Workspace {
            id,
            idx: id as u8,
            name: None,
            output: output.map(str::to_string),
            is_urgent: false,
            is_active: is_focused,
            is_focused,
            active_window_id: None,
        }
    }

    fn window(id: u64, workspace_id: u64, is_focused: bool) -> Window {
        Window {
            id,
            title: None,
            app_id: None,
            pid: None,
            workspace_id: Some(workspace_id),
            is_focused,
            is_floating: false,
            is_urgent: false,
            layout: WindowLayout {
                pos_in_scrolling_layout: Some((1, 1)),
                tile_size: (0.0, 0.0),
                window_size: (0, 0),
                tile_pos_in_workspace_view: None,
                window_offset_in_tile: (0.0, 0.0),
            },
            focus_timestamp: None,
        }
    }

    fn layout_from(workspaces: Vec<Workspace>, windows: Vec<Window>) -> Layout {
        let mut event_state = EventStreamState::default();
        event_state.workspaces.workspaces = workspaces.into_iter().map(|w| (w.id, w)).collect();
        event_state.windows.windows = windows.into_iter().map(|w| (w.id, w)).collect();
        let mut layout = Layout::new(Mode::Master);
        copy_event_state_to_layout(&event_state, &Layout::new(Mode::Master), &mut layout);
        layout
    }

    #[test]
    fn workspaces_without_output_have_no_focused_workspace() {
        // what niri reports while no output is connected
        let layout = layout_from(
            vec![workspace(1, None, false), workspace(2, None, false)],
            vec![window(10, 1, false)],
        );

        assert_eq!(layout.workspaces.len(), 2);
        assert!(layout.get_focused_workspace().is_none());
    }

    #[test]
    fn focused_workspace_is_found_when_an_output_is_connected() {
        let layout = layout_from(
            vec![workspace(1, Some("eDP-1"), true), workspace(2, Some("eDP-1"), false)],
            vec![window(10, 1, true)],
        );

        let focused = layout.get_focused_workspace().expect("workspace 1 is focused");
        assert_eq!(focused.id, 1);
        assert_eq!(focused.output.as_deref(), Some("eDP-1"));
    }
}
