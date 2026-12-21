//! Paths of the file system in the parameters of commands.
//!
//! In the JSON schema they carry `"x-msh-path"`, so a program that runs commands for others (the
//! server) can tell them from other texts. A plain `PathBuf` in parameters fails the test
//! `no_command_takes_a_plain_path`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::Deref;
use std::path::{Path, PathBuf};

/// Key of the schema that names the kind of a path: `library`, `input` or `output`.
pub const PATH_KEY: &str = "x-msh-path";

macro_rules! path_type {
    ($(#[$doc:meta])* $name:ident, $kind:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
        #[serde(transparent)]
        #[schemars(inline, extend("x-msh-path" = $kind))]
        pub struct $name(PathBuf);

        impl Deref for $name {
            type Target = PathBuf;
            fn deref(&self) -> &PathBuf {
                &self.0
            }
        }

        impl AsRef<Path> for $name {
            fn as_ref(&self) -> &Path {
                &self.0
            }
        }

        impl From<$name> for PathBuf {
            fn from(p: $name) -> Self {
                p.0
            }
        }
    };
}

path_type!(
    /// A furniture or texture library known to the catalog (see `library_list`).
    LibraryPath,
    "library"
);
path_type!(
    /// A file the command reads.
    InputPath,
    "input"
);
path_type!(
    /// A file the command writes.
    OutputPath,
    "output"
);
