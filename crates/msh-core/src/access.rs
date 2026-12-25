//! Which commands may be run over the network, and by whom.
//!
//! Every command is listed here: one that is missing is refused by the server, and the test
//! `every_command_has_an_access_mark` fails. `CommandSpec::modifies` does not say it, because
//! undo, saving and all changes of libraries are registered as not modifying the home.

/// Who may run a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Only programs on the same machine: it needs files of the machine or replaces the home
    Desktop,
    /// Browsers with the editor
    Editor,
    /// Also browsers that only show the home; the command changes nothing at all
    Viewer,
}

/// The mark of a command, `None` if it is not listed.
pub fn of(command: &str) -> Option<Access> {
    Some(match command {
        // Replace the home the browsers have open; the server opens and creates homes itself
        "home_new" | "home_open" => Access::Desktop,
        // Write files of the machine
        "export_plan" | "export_document" | "export_furniture_csv" => Access::Desktop,

        // Files come from the browser first; the server knows them and the libraries by names of
        // its own. The catalog servers of the user stay on the desktop, see `refused`
        "furniture_import" | "texture_import" | "online_search" | "online_download" => {
            Access::Editor
        }
        "library_list"
        | "library_import"
        | "library_set_visible"
        | "library_remove"
        | "library_create"
        | "library_rename"
        | "library_items"
        | "library_item"
        | "library_update_item"
        | "library_update_items"
        | "library_move_items"
        | "library_copy_items"
        | "library_remove_items"
        | "library_add_category"
        | "library_categories"
        | "library_set_icon"
        | "library_add_from_home"
        | "library_undo"
        | "library_redo"
        | "library_history" => Access::Editor,

        // Only read the home
        "home_describe"
        | "camera_get"
        | "viewpoint_list"
        | "guide_list"
        | "sun_get"
        | "render_settings_get"
        | "camera_path_get" => Access::Viewer,

        // Read more than a viewer shows, or ask services on the internet
        "stair_calc"
        | "room_walls"
        | "catalog_search"
        | "dimension_chain_calc"
        | "view_plan_image"
        | "location_search"
        | "location_map" => Access::Editor,
        // The catalog as a whole
        "catalog_set_category" => Access::Editor,
        // The home as a whole
        "home_save"
        | "home_set"
        | "compass_update"
        | "location_set"
        | "sun_update"
        | "view3d_update"
        | "render_settings_update"
        | "video_settings_update"
        | "background_image_set"
        | "background_image_update"
        | "background_image_remove" => Access::Editor,
        // Editing in general
        "edit_copy" | "edit_paste" | "edit_paste_style" | "edit_duplicate" | "edit_move"
        | "edit_delete" | "edit_undo" | "edit_redo" | "edit_flip" | "edit_rotate" => Access::Editor,
        "level_add" | "level_update" | "level_duplicate" | "level_select" => Access::Editor,
        // Building
        "wall_add"
        | "wall_add_path"
        | "wall_update"
        | "wall_set_angle"
        | "wall_join"
        | "wall_detach"
        | "wall_split"
        | "wall_reverse"
        | "wall_opening_add"
        | "room_add"
        | "room_update"
        | "room_walls_update"
        | "roof_add"
        | "roof_update"
        | "stair_add"
        | "stair_update"
        | "opening_add"
        | "opening_update"
        | "door_threshold_update"
        | "surface_copy"
        | "texture_apply"
        | "texture_adjust" => Access::Editor,
        // Furniture
        "furniture_add"
        | "furniture_add_in_wall"
        | "furniture_replace"
        | "furniture_update"
        | "furniture_align"
        | "furniture_align_points"
        | "furniture_distribute"
        | "furniture_group"
        | "furniture_ungroup" => Access::Editor,
        // Drawing
        "guide_add"
        | "guide_update"
        | "guide_clear"
        | "polyline_add"
        | "polyline_update"
        | "label_add"
        | "label_update"
        | "dimension_add"
        | "dimension_add_height"
        | "dimension_update"
        | "dimension_chain_add"
        | "dimension_chain_update"
        | "dimension_style_set"
        | "elevation_mark_add"
        | "elevation_mark_update" => Access::Editor,
        // Cameras
        "camera_set" | "viewpoint_store" | "viewpoint_go" | "viewpoint_rename"
        | "viewpoint_delete" | "camera_path_add" | "camera_path_remove" | "camera_path_move"
        | "camera_path_clear" => Access::Editor,
        _ => return None,
    })
}

/// Whether a command that may be run over the network must not run with these parameters: a feed
/// is any address or file its user names, and the server would read it for them. Only the known
/// sources pass, because a parameter can be written in several ways.
pub fn refused(command: &str, params: &serde_json::Value) -> bool {
    const FREE_SOURCES: [&str; 3] = ["sh3d", "ambientcg", "polyhaven"];
    let source = params["source"].as_str();
    command.starts_with("online_") && !source.is_some_and(|s| FREE_SOURCES.contains(&s))
}
