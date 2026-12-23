use serde::{Deserialize, Serialize};

use crate::Password;

/// A change names the `revision` of what the user saw, so that nothing is overwritten
/// that was changed elsewhere in the meantime.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Overview,
    /// New shares are stored in the registry.
    CreateShare {
        revision: String,
        name: String,
        settings: ShareSettings,
    },
    ChangeShare {
        store: ShareStore,
        revision: String,
        name: String,
        settings: ShareSettings,
    },
    /// Keeps the files in the share.
    RemoveShare {
        store: ShareStore,
        revision: String,
        name: String,
    },
    /// Makes Samba read the registry too.
    UseRegistry {
        revision: String,
    },
    /// For a Linux user that exists.
    SetPassword {
        username: String,
        password: Password,
    },
    CreateExport {
        revision: String,
        export: ExportSettings,
    },
    ChangeExport {
        revision: String,
        line: usize,
        export: ExportSettings,
    },
    /// Keeps the files in the folder.
    RemoveExport {
        revision: String,
        line: usize,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Overview(Overview),
    Done,
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {}

/// A part is empty when its software is not installed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Overview {
    pub samba: Option<Samba>,
    pub nfs: Option<Nfs>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Samba {
    pub is_running: bool,
    /// Without this, shares in the registry are not offered to anybody.
    pub uses_registry: bool,
    pub file_revision: String,
    pub registry_revision: String,
    pub shares: Vec<Share>,
    pub users: Vec<ShareUser>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareStore {
    File,
    Registry,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Share {
    pub store: ShareStore,
    pub name: String,
    /// Printers and home folders, which Samba treats differently from a folder.
    pub is_special: bool,
    pub settings: ShareSettings,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ShareSettings {
    pub path: String,
    pub comment: String,
    pub is_writable: bool,
    pub allows_guests: bool,
    pub is_visible: bool,
    /// Names separated by spaces, with `@` before a group. Empty for every Samba user.
    pub valid_users: String,
    /// Every other setting of the share.
    pub other: Vec<Setting>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Setting {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ShareUser {
    pub username: String,
    pub has_password: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Nfs {
    pub is_running: bool,
    /// The revision of the file that gets new exports.
    pub revision: String,
    pub exports: Vec<Export>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Export {
    pub file: String,
    pub revision: String,
    /// The first line of the export in its file. With `revision` it names the export.
    pub line: usize,
    /// Options in the file that apply to every client of this export.
    pub defaults: String,
    pub settings: ExportSettings,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExportSettings {
    pub path: String,
    pub clients: Vec<ExportClient>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExportClient {
    /// An address, a network such as `192.0.2.0/24`, a name, or `*` for everybody.
    pub host: String,
    pub is_writable: bool,
    /// Every option except `rw` and `ro`, separated by commas.
    pub options: String,
}
