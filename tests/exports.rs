//! Changes to NFS exports, on files of their own and with a stand-in for `exportfs`.
//! The last test uses the real tool, but only for a rehearsal, which the server does not
//! notice. It needs root and the NFS server, so it only runs when asked for:
//!
//! ```sh
//! cargo test --test exports --no-run
//! sudo PATH_THAT_CARGO_PRINTED --ignored
//! ```
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    os::unix::fs::symlink,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use homepanel_agent::{
    areas::{
        Context,
        shares::{
            exportfs::{ExportFiles, ExportTool, Exportfs, Rehearsal},
            exports,
            nfs::NfsServer,
            offers,
        },
    },
    audit::{self, Actor},
    config_writer::ConfigWriter,
    database::Database,
};
use homepanel_protocol::{
    AgentError, AuditResult, ChangeStep,
    areas::shares::{ExportClient, ExportSettings},
};
use tempfile::TempDir;

const TOOL_ERROR: &str = "exportfs: /etc/exports:9: unknown keyword \"bogus\"";
const FLUSH_ERROR: &str = "exportfs: cannot write to the kernel";

#[derive(Default)]
struct State {
    files: Vec<PathBuf>,
    active: String,
    /// Stops before it changes anything.
    is_reload_broken: bool,
    /// Complains about another export, but does its work.
    is_reload_unhappy: bool,
    is_flush_broken: bool,
    flushes: usize,
}

#[derive(Default)]
struct FakeTool(Mutex<State>);

impl FakeTool {
    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.0.lock().unwrap());
    }
}

/// Spells out the defaults, as `exportfs` does.
fn spell_out(text: &str, host_names: &str) -> String {
    let mut offered = String::new();
    for entry in exports::parse(text) {
        for client in &entry.settings.clients {
            let has_letters = client
                .host
                .contains(|next: char| next.is_ascii_alphabetic());
            if has_letters && !host_names.contains(&client.host) {
                continue;
            }
            let mut access = "ro";
            if client.is_writable {
                access = "rw";
            }
            let mut squash = "root_squash";
            if client.options.contains("no_root_squash") {
                squash = "no_root_squash";
            }
            let path = entry.settings.path.trim_end_matches('/');
            offered.push_str(&format!(
                "{path}\t{}({access},sync,{squash})\n",
                client.host
            ));
        }
    }

    offered
}

impl ExportTool for FakeTool {
    fn rehearse(&self, exports: &str, hosts: &str) -> Rehearsal {
        Rehearsal {
            offered: spell_out(exports, hosts),
            error: None,
        }
    }

    fn reload(&self) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        if state.is_reload_broken {
            return Err(TOOL_ERROR.to_owned());
        }
        let texts = state.files.iter().map(fs::read_to_string);
        let text: String = texts.map(Result::unwrap_or_default).collect();
        // The server writes the main name of a host.
        state.active = spell_out(&text, "localhost").replace("localhost", "127.0.0.1");
        if state.is_reload_unhappy {
            return Err("exportfs: Failed to stat /srv/gone".to_owned());
        }

        Ok(())
    }

    fn flush(&self) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        state.flushes += 1;
        if state.is_flush_broken {
            return Err(FLUSH_ERROR.to_owned());
        }

        Ok(())
    }

    fn active(&self) -> Result<String, String> {
        Ok(self.0.lock().unwrap().active.clone())
    }
}

struct Server {
    folder: TempDir,
    database: Arc<Database>,
    tool: Arc<FakeTool>,
    nfs: NfsServer,
}

impl Server {
    /// `FOLDER` in `text` is a folder that exists.
    fn new(text: &str) -> Self {
        let folder = TempDir::new().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        for name in ["media", "other", "exports.d"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let files = ExportFiles {
            main: root.join("exports"),
            more: root.join("exports.d"),
        };
        let text = text.replace("FOLDER", &root.display().to_string());
        fs::write(&files.main, text).unwrap();

        let tool = Arc::new(FakeTool::default());
        tool.change(|state| {
            state.files = vec![files.main.clone(), files.more.join("more.exports")];
        });
        tool.reload().unwrap();
        let database = Arc::new(Database::open(&root.join("test.db")).unwrap());
        let writer = ConfigWriter::new(Arc::clone(&database), root.join("backups"));
        let nfs = NfsServer::on(
            Arc::new(writer),
            files,
            Arc::clone(&tool) as Arc<dyn ExportTool>,
        );

        Self {
            folder,
            database,
            tool,
            nfs,
        }
    }

    fn path(&self, name: &str) -> String {
        let root = fs::canonicalize(self.folder.path()).unwrap();

        root.join(name).display().to_string()
    }

    fn text(&self) -> String {
        fs::read_to_string(self.path("exports")).unwrap()
    }

    fn active(&self) -> String {
        self.tool.active().unwrap()
    }

    /// Changes the first export, or removes it without `clients`.
    fn change(&self, clients: Option<Vec<ExportClient>>) -> Result<(), AgentError> {
        let actor = Actor {
            username: Some("alice".to_owned()),
            client_address: "192.0.2.1".to_owned(),
        };
        let context = Context::new(&actor, "alice", 1, &self.database);
        let first = self.nfs.overview().unwrap().exports.remove(0);
        let Some(clients) = clients else {
            return self.nfs.remove(&context, &first.revision, first.line);
        };
        let settings = ExportSettings {
            path: first.settings.path,
            clients,
        };

        self.nfs
            .change(&context, &first.revision, first.line, &settings)
    }

    fn last_result(&self) -> AuditResult {
        let page = audit::list(&self.database.lock(), None, 0).unwrap();

        page.entries[0].result
    }

    /// The change is refused with the tool's error, and the file is as it was.
    fn assert_refused(&self, clients: Option<Vec<ExportClient>>, difference: &str) {
        let before = self.text();

        let error = self.change(clients).unwrap_err();

        let AgentError::ChangeFailed {
            step,
            message,
            restore_error,
            ..
        } = error
        else {
            panic!("expected a failed change, got {error:?}");
        };
        assert_eq!(step, ChangeStep::HealthCheck);
        assert!(message.contains(difference), "{message}");
        assert!(message.contains(TOOL_ERROR), "{message}");
        assert_eq!(restore_error, None);
        assert_eq!(self.text(), before);
        assert_eq!(self.last_result(), AuditResult::Failed);
    }
}

fn client(host: &str, is_writable: bool, options: &str) -> ExportClient {
    ExportClient {
        host: host.to_owned(),
        is_writable,
        options: options.to_owned(),
    }
}

#[test]
fn access_that_stays_open_is_never_called_removed() {
    let server = Server::new("FOLDER/media 192.0.2.5(rw) 192.0.2.6(rw,no_root_squash)\n");
    server.tool.change(|state| state.is_reload_broken = true);
    let first = client("192.0.2.5", true, "");
    let second = client("192.0.2.6", true, "no_root_squash");

    server.assert_refused(None, "is still open to 192.0.2.5");
    server.assert_refused(Some(vec![first.clone()]), "is still open to 192.0.2.6");
    server.assert_refused(
        Some(vec![client("192.0.2.5", false, ""), second]),
        "still uses other options",
    );
    server.assert_refused(
        Some(vec![first, client("192.0.2.6", true, "")]),
        "still uses other options",
    );
}

#[test]
fn a_change_that_the_server_follows_is_saved() {
    let server = Server::new("FOLDER/media/ 192.0.2.5(rw) 192.0.2.6(rw)\n");

    server
        .change(Some(vec![client("192.0.2.5", false, "")]))
        .unwrap();
    assert!(server.active().contains("192.0.2.5(ro"));
    assert!(!server.active().contains("192.0.2.6"));

    server.change(None).unwrap();
    assert_eq!(server.active(), "");
    assert_eq!(server.text(), "");
    assert_eq!(server.last_result(), AuditResult::Succeeded);
    assert_eq!(server.tool.0.lock().unwrap().flushes, 0);
}

#[test]
fn trouble_with_another_export_does_not_stop_a_removal() {
    let server = Server::new("FOLDER/media 192.0.2.5(rw)\nFOLDER/other 192.0.2.5(rw)\n");
    server.tool.change(|state| state.is_reload_unhappy = true);

    server.change(None).unwrap();

    assert!(!server.active().contains("media"));
    assert_eq!(server.tool.0.lock().unwrap().flushes, 1);
}

#[test]
fn a_kernel_that_was_not_told_makes_the_change_fail() {
    let server = Server::new("FOLDER/media 192.0.2.5(rw)\n");
    server.tool.change(|state| {
        state.is_reload_unhappy = true;
        state.is_flush_broken = true;
    });

    let error = server.change(None).unwrap_err();

    let AgentError::ChangeFailed { step, message, .. } = error else {
        panic!("expected a failed change, got {error:?}");
    };
    assert_eq!(step, ChangeStep::Apply);
    assert!(message.contains(FLUSH_ERROR));
    assert!(server.text().contains("192.0.2.5"));
}

#[test]
fn another_file_can_still_offer_the_folder() {
    let server = Server::new("FOLDER/media 192.0.2.5(rw)\n");
    let more = format!("{} 192.0.2.6(ro)\n", server.path("media"));
    fs::write(server.path("exports.d/more.exports"), more).unwrap();
    server.tool.reload().unwrap();

    server.change(None).unwrap();

    assert!(server.active().contains("192.0.2.6"));
}

#[test]
fn a_folder_behind_a_link_is_checked_by_its_real_path() {
    let server = Server::new("FOLDER/link 192.0.2.5(rw)\n");
    symlink(server.path("media"), server.path("link")).unwrap();
    server.tool.change(|state| {
        state.active = state.active.replace("/link\t", "/media\t");
        state.is_reload_broken = true;
    });

    let error = server.change(None).unwrap_err();

    assert!(format!("{error:?}").contains("is still open to 192.0.2.5"));
}

#[test]
fn a_host_may_be_known_by_another_name() {
    let server = Server::new("FOLDER/media localhost(rw) 192.0.2.6(rw)\n");
    assert!(server.active().contains("127.0.0.1(rw"));

    server
        .change(Some(vec![client("localhost", true, "")]))
        .unwrap();

    assert!(!server.active().contains("192.0.2.6"));
}

#[test]
#[ignore = "needs root and the NFS server"]
fn the_real_tool_can_rehearse_without_changing_the_server() {
    let folder = TempDir::new_in("/run").unwrap();
    let path = folder.path().display().to_string();
    let before = Exportfs.active().unwrap();
    let text = format!(
        "{path} 192.0.2.5(rw,no_root_squash,no_subtree_check) name.example.com(ro)\n\
         /hpt-gone 192.0.2.6(rw)\n"
    );

    let hosts = "192.0.2.7 name.example.com\n";
    let rehearsal = Exportfs.rehearse(&text, hosts);

    assert!(rehearsal.error.unwrap().contains("/hpt-gone"));
    let active = rehearsal.offered.replace(",no_root_squash", ",root_squash");
    assert_ne!(active, rehearsal.offered);
    let paths = [folder.path().to_owned()];
    assert!(offers::compare(&paths, &rehearsal.offered, &rehearsal.offered).is_ok());
    let error = offers::compare(&paths, &rehearsal.offered, &active).unwrap_err();
    assert!(error.contains("other options"), "{error}");
    assert!(rehearsal.offered.contains("name.example.com(ro"));
    let broken = Exportfs.rehearse(&format!("{path} *(bogus)\n"), hosts);
    assert!(broken.error.unwrap().contains("bogus"));
    assert_eq!(Exportfs.active().unwrap(), before);
}
