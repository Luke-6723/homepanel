#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use homepanel_agent::areas::shares::{
    exports, nfs,
    registry::{Registry, RegistryTool},
    samba, smb_conf,
    snapshots::Snapshots,
};
use homepanel_protocol::{
    AgentError, ChangeStep,
    areas::shares::{ExportClient, ExportSettings, Setting, ShareSettings},
};
use tempfile::TempDir;

const CONFIG: &str = "\
# Written by hand
[global]
   workgroup = EXAMPLE
   ; the end of the general part

[Media]
	comment = Films
	path = /srv/media
	# who can write
	writeable = yes
	valid users = alice \\
		@family
	create mask = 0644
	vfs objects = catia

# Do not touch this one
[backup]
   path = /srv/backup
";

fn media() -> ShareSettings {
    smb_conf::read_share(CONFIG, "media", &[CONFIG])
}

fn setting(name: &str, value: &str) -> Setting {
    Setting {
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

/// The lines that differ, as `-old` and `+new`.
fn changed_lines(before: &str, after: &str) -> Vec<String> {
    let removed = before.lines().filter(|line| !after.contains(line));
    let added = after.lines().filter(|line| !before.contains(line));

    removed
        .map(|line| format!("-{line}"))
        .chain(added.map(|line| format!("+{line}")))
        .collect()
}

#[test]
fn a_share_is_read_with_every_name_a_setting_has() {
    let share = media();

    assert_eq!(share.path, "/srv/media");
    assert!(share.is_writable, "writeable is the opposite of read only");
    assert!(share.is_visible);
    assert!(!share.allows_guests);
    assert_eq!(share.valid_users, "alice @family");
    let other = [
        setting("create mask", "0644"),
        setting("vfs objects", "catia"),
    ];
    assert_eq!(share.other, other);
    assert_eq!(smb_conf::section_names(CONFIG), ["Media", "backup"]);
}

#[test]
fn general_settings_apply_to_a_share_that_does_not_say_otherwise() {
    let file = "[global]\nread only = no\npublic = yes\n[a]\npath = /a\nguest ok = no\n";

    let share = smb_conf::read_share(file, "a", &[file]);

    assert!(share.is_writable);
    assert!(!share.allows_guests);
}

#[test]
fn an_edit_touches_only_the_lines_that_change() {
    let mut wanted = media();
    wanted.is_writable = false;
    wanted.is_visible = false;
    wanted.other[0].value = "0600".to_owned();

    let changed = smb_conf::change_share(CONFIG, "Media", &media(), &wanted);

    assert_eq!(
        changed_lines(CONFIG, &changed),
        [
            "-\twriteable = yes",
            "-\tcreate mask = 0644",
            "+\twriteable = no",
            "+\tcreate mask = 0600",
            "+\tbrowseable = no",
        ]
    );
    assert_eq!(smb_conf::read_share(&changed, "media", &[]), wanted);
}

#[test]
fn a_cleared_setting_loses_all_its_lines() {
    let mut wanted = media();
    wanted.valid_users.clear();
    wanted.comment.clear();
    wanted.other.pop();

    let changed = smb_conf::change_share(CONFIG, "Media", &media(), &wanted);

    assert!(!changed.contains("@family") && !changed.contains("Films"));
    assert!(!changed.contains("catia"));
    assert!(changed.contains("# who can write"));
    assert_eq!(smb_conf::read_share(&changed, "media", &[]), wanted);
}

#[test]
fn nothing_changes_without_a_difference() {
    let same = smb_conf::change_share(CONFIG, "Media", &media(), &media());

    assert_eq!(same, CONFIG);
}

#[test]
fn a_file_without_a_last_line_break_can_be_edited() {
    let file = "[a]\npath = /a";
    let current = smb_conf::read_share(file, "a", &[]);
    let mut wanted = current.clone();
    wanted.comment = "New".to_owned();

    let changed = smb_conf::change_share(file, "a", &current, &wanted);

    assert_eq!(changed, "[a]\npath = /a\ncomment = New\n");
}

#[test]
fn removing_a_share_keeps_the_comments_of_the_next_one() {
    let changed = smb_conf::remove_share(CONFIG, "media");

    assert_eq!(smb_conf::section_names(&changed), ["backup"]);
    assert!(changed.contains("# Do not touch this one\n[backup]"));
    assert!(changed.starts_with("# Written by hand\n[global]"));
}

#[test]
fn the_registry_is_added_to_the_general_settings() {
    assert!(!smb_conf::uses_registry(CONFIG));

    let changed = smb_conf::with_registry(CONFIG);

    assert!(smb_conf::uses_registry(&changed));
    assert_eq!(changed_lines(CONFIG, &changed), ["+   include = registry"]);
    assert!(smb_conf::uses_registry(&smb_conf::with_registry("")));
    assert!(smb_conf::uses_registry("[global]\nregistry shares = yes\n"));
}

#[test]
fn share_names_that_samba_would_misread_are_refused() {
    for name in ["media", "My share", "2nd-disk", "Fotos é"] {
        assert!(samba::check_new_name(name).is_ok(), "{name}");
    }
    for name in [
        "", "-x", " a", "a]", "a\nb", "Global", "homes", "ipc$", "a/b",
    ] {
        assert!(samba::check_new_name(name).is_err(), "{name:?}");
    }
}

#[test]
fn users_are_split_like_samba_does() {
    let users = samba::split_users(r#""@staff" "two words", alice  @family"#);

    assert_eq!(users, ["@staff", "two words", "alice", "@family"]);
}

/// A registry in memory. `breaks_at` makes one step fail, once.
#[derive(Default)]
struct FakeRegistry {
    text: Mutex<String>,
    breaks_at: Mutex<Option<ChangeStep>>,
}

impl FakeRegistry {
    fn step(&self, step: ChangeStep) -> Result<(), String> {
        let mut breaks_at = self.breaks_at.lock().unwrap();
        if *breaks_at != Some(step) {
            return Ok(());
        }
        *breaks_at = None;

        Err(format!("tool said no at {step:?}"))
    }
}

struct Shared(Arc<FakeRegistry>);

impl RegistryTool for Shared {
    fn list(&self) -> Result<String, String> {
        Ok(self.0.text.lock().unwrap().clone())
    }

    fn check(&self, _candidate: &Path) -> Result<(), String> {
        self.0.step(ChangeStep::Validate)
    }

    fn import(&self, file: &Path, name: &str) -> Result<(), String> {
        self.0.step(ChangeStep::Write)?;
        let mut text = self.0.text.lock().unwrap();
        let mut others = smb_conf::remove_share(&text, name);
        others.push_str(&fs::read_to_string(file).unwrap());
        *text = others;

        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.0.step(ChangeStep::Write)?;
        let mut text = self.0.text.lock().unwrap();
        *text = smb_conf::remove_share(&text, name);

        Ok(())
    }

    fn reload(&self) -> Result<(), String> {
        self.0.step(ChangeStep::Apply)
    }
}

const STORED: &str = "[a]\n\tpath = /a\n\n[b]\n\tpath = /b\n";
const NEW_A: &str = "[a]\n\tpath = /a\n\tcomment = New\n";

struct RegistryFixture {
    tool: Arc<FakeRegistry>,
    registry: Registry,
    folder: TempDir,
}

impl RegistryFixture {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let tool = Arc::new(FakeRegistry::default());
        *tool.text.lock().unwrap() = STORED.to_owned();
        let registry = Registry::new(
            Box::new(Shared(Arc::clone(&tool))),
            folder.path().join("backups"),
        );

        Self {
            tool,
            registry,
            folder,
        }
    }

    fn text(&self) -> String {
        self.tool.text.lock().unwrap().clone()
    }
}

#[test]
fn a_registry_change_is_backed_up_and_leaves_other_shares_alone() {
    let fixture = RegistryFixture::new();

    fixture.registry.change(STORED, "a", Some(NEW_A)).unwrap();

    let text = fixture.text();
    assert_eq!(smb_conf::read_share(&text, "a", &[]).comment, "New");
    assert_eq!(smb_conf::read_share(&text, "b", &[]).path, "/b");
    let mut backups = fs::read_dir(fixture.folder.path().join("backups")).unwrap();
    let backup = backups.next().unwrap().unwrap().path();
    assert_eq!(fs::read_to_string(backup).unwrap(), STORED);
}

#[test]
fn a_registry_change_that_fails_is_undone() {
    for step in [ChangeStep::Validate, ChangeStep::Write, ChangeStep::Apply] {
        for (name, section) in [
            ("a", Some(NEW_A)),
            ("b", None),
            ("new", Some("[new]\n\tpath = /n\n")),
        ] {
            if section.is_none() && step == ChangeStep::Validate {
                continue;
            }
            let fixture = RegistryFixture::new();
            *fixture.tool.breaks_at.lock().unwrap() = Some(step);

            let result = fixture.registry.change(STORED, name, section);

            let Err(AgentError::ChangeFailed {
                step: failed_step,
                message,
                restore_error: None,
                ..
            }) = result
            else {
                panic!("expected a restored failure for {name}, got {result:?}");
            };
            assert_eq!(failed_step, step);
            assert!(message.contains("tool said no"));
            let text = fixture.text();
            assert_eq!(smb_conf::read_share(&text, "a", &[]).comment, "");
            assert_eq!(smb_conf::read_share(&text, "b", &[]).path, "/b");
            assert_eq!(smb_conf::section_names(&text).len(), 2);
        }
    }
}

#[test]
fn a_registry_change_made_elsewhere_stops_the_write_and_is_shown() {
    let fixture = RegistryFixture::new();
    let seen = STORED.replace("/b", "/old");

    let result = fixture.registry.change(&seen, "a", Some(NEW_A));

    let Err(AgentError::ChangedOutside { difference, .. }) = result else {
        panic!("expected a refusal, got {result:?}");
    };
    assert!(difference.contains("-\tpath = /old") && difference.contains("+\tpath = /b"));
    assert_eq!(fixture.text(), STORED);
}

const EXPORTS: &str = "\
# Example: /srv/x  host(rw)
/srv/media  192.0.2.0/24(rw,sync,no_subtree_check)   198.51.100.7(ro,anonuid=5)  # films

/srv/all -sync,rw *.example.com \\
    backup.example.com(ro)
/srv/two\\040words 2001:db8::/32(no_root_squash,ro)
\"/srv/quoted path\" @group(rw)
";

fn client(host: &str, is_writable: bool, options: &str) -> ExportClient {
    ExportClient {
        host: host.to_owned(),
        is_writable,
        options: options.to_owned(),
    }
}

#[test]
fn exports_are_read() {
    let entries = exports::parse(EXPORTS);

    let paths: Vec<_> = entries
        .iter()
        .map(|entry| (entry.line(), entry.settings.path.as_str()))
        .collect();
    assert_eq!(
        paths,
        [
            (2, "/srv/media"),
            (4, "/srv/all"),
            (6, "/srv/two words"),
            (7, "/srv/quoted path"),
        ]
    );
    assert_eq!(
        entries[0].settings.clients,
        [
            client("192.0.2.0/24", true, "sync,no_subtree_check"),
            client("198.51.100.7", false, "anonuid=5"),
        ]
    );
    assert_eq!(entries[1].defaults, "-sync,rw");
    assert_eq!(
        entries[1].settings.clients,
        [
            client("*.example.com", true, ""),
            client("backup.example.com", false, ""),
        ]
    );
}

#[test]
fn an_edited_export_keeps_its_comment_defaults_and_neighbours() {
    let entries = exports::parse(EXPORTS);
    let mut wanted = entries[0].settings.clone();
    wanted.clients[0].is_writable = false;

    let line = exports::write_entry(&wanted, Some(&entries[0]));
    let changed = exports::replace(EXPORTS, &entries[0], Some(&line));

    assert_eq!(
        changed.lines().nth(1).unwrap(),
        "/srv/media 192.0.2.0/24(ro,sync,no_subtree_check) 198.51.100.7(ro,anonuid=5) # films"
    );
    assert_eq!(changed.lines().count(), EXPORTS.lines().count());

    let mut wanted = entries[1].settings.clone();
    wanted.clients.push(client("192.0.2.9", false, "sync"));
    assert_eq!(
        exports::write_entry(&wanted, Some(&entries[1])),
        "/srv/all -sync,rw *.example.com backup.example.com(ro) 192.0.2.9(ro,sync)"
    );
}

#[test]
fn a_removed_export_takes_only_its_own_lines() {
    let entries = exports::parse(EXPORTS);

    let changed = exports::replace(EXPORTS, &entries[1], None);

    assert_eq!(exports::parse(&changed).len(), 3);
    assert!(!changed.contains("backup.example.com"));
    assert!(changed.contains("# films\n\n/srv/two"));
}

#[test]
fn a_new_export_can_have_any_folder_name() {
    let settings = ExportSettings {
        path: "/srv/a #1 \"b\"".to_owned(),
        clients: vec![client("*", false, "")],
    };

    let line = exports::write_entry(&settings, None);
    let text = exports::append("/srv/x host(ro)", &line);

    assert_eq!(line, r"/srv/a\040\0431\040\042b\042 *(ro)");
    assert_eq!(exports::parse(&text)[1].settings, settings);
}

#[test]
fn a_client_cannot_add_words_to_the_line() {
    assert!(nfs::check_client(&client("192.0.2.0/24", true, "sync,sec=krb5p:sys")).is_ok());

    for bad in [
        client("", true, ""),
        client("a b", true, ""),
        client("-rw", true, ""),
        client("*", true, "sync) *(rw"),
        client("*", true, "sync,rw"),
        client("*", true, "sync\n/etc"),
    ] {
        assert!(nfs::check_client(&bad).is_err(), "{bad:?}");
    }
}

#[test]
fn only_what_the_user_was_shown_can_be_changed() {
    let snapshots = Snapshots::new();
    let first = snapshots.remember("file", b"same", 1);
    let second = snapshots.remember("other file", b"same", 2);

    assert_eq!(snapshots.find(&first).unwrap(), 1);
    assert_eq!(snapshots.find(&second).unwrap(), 2);
    assert!(snapshots.find("unknown").is_err());
}

#[test]
fn a_pool_gets_one_lasting_identity_for_all_clients() {
    let settings = ExportSettings {
        path: "/srv/pool".to_owned(),
        clients: vec![client("a", true, "sync"), client("b", false, "")],
    };
    assert_eq!(nfs::with_identity(&settings, false), settings);

    let first = nfs::with_identity(&settings, true);

    let identity = first.clients[1].options.clone();
    assert_eq!(identity.len(), "fsid=".len() + 36);
    assert_eq!(first.clients[0].options, format!("sync,{identity}"));
    assert_eq!(nfs::with_identity(&first, true), first);
}
