//! A test program of its own: the folder is chosen once per process.

use msh_catalog::folders;
use std::path::Path;

#[test]
fn the_folder_chosen_by_the_program_holds_everything() {
    folders::set_data_dir("srv/msh".into());
    folders::set_data_dir("another".into());
    let root = Path::new("srv/msh");
    assert_eq!(folders::recovery_dir(), Some(root.join("recovery")));
    assert!(
        folders::libraries_dir()
            .unwrap()
            .starts_with(root.join("libraries"))
    );
}
