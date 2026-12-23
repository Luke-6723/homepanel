//! Tries the storage area on loop devices and a pool of its own. It needs root and changes
//! nothing else, so it only runs when asked for:
//!
//! ```sh
//! cargo test --test storage_devices --no-run
//! sudo env HOMEPANEL_TEST_DISKS=1 HOMEPANEL_FSTAB=/tmp/hpt-lab/fstab \
//!   PATH_THAT_CARGO_PRINTED --ignored
//! ```
#![allow(clippy::unwrap_used)]

use std::{
    env, fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::Duration,
};

use homepanel_agent::{
    areas::{Areas, Dependencies},
    audit::Actor,
    database::Database,
    sessions::Session,
};
use homepanel_protocol::{
    AgentError,
    areas::{
        AreaRequest, AreaResponse,
        storage::{Disk, Location, Overview, PoolChange, PrepareDisk, Request, Response},
    },
};
use tempfile::TempDir;

const POOL: &str = "/mnt/hpt-pool";
const MEMBERS: [&str; 2] = ["/mnt/hpt-one", "/mnt/hpt-two"];
const ADDED: &str = "/mnt/hpt-three";
const RAID: &str = "/dev/md/hpt-raid";
const RAID_MEMBER: &str = "/mnt/hpt-raid";
const RAID_POOL: &str = "/mnt/hpt-raid-pool";
/// The kernel remembers for a second what a pool holds.
const KERNEL_CACHE: Duration = Duration::from_millis(1500);
const FIRST_LINE: &str = "# kept   as it is\n";

fn run(program: &str, arguments: &[&str]) -> String {
    let output = Command::new(program).args(arguments).output().unwrap();
    assert!(
        output.status.success(),
        "{program} {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn try_run(program: &str, arguments: &[&str]) {
    let _ = Command::new(program).args(arguments).output();
}

struct Lab {
    areas: Areas,
    folder: PathBuf,
    loops: Vec<String>,
    _state: TempDir,
}

impl Lab {
    fn new() -> Self {
        let fstab = PathBuf::from(env::var("HOMEPANEL_FSTAB").unwrap());
        let folder = fstab.parent().unwrap().to_owned();
        assert!(folder.ends_with("hpt-lab"), "refusing to use {fstab:?}");
        assert!(env::var_os("HOMEPANEL_TEST_DISKS").is_some());
        fs::create_dir_all(&folder).unwrap();

        let state = TempDir::new().unwrap();
        let database = Arc::new(Database::open(&state.path().join("test.db")).unwrap());
        let mut lab = Self {
            areas: Areas::new(Dependencies::new(database, state.path())),
            folder,
            loops: Vec::new(),
            _state: state,
        };
        lab.make_pool(&fstab);

        lab
    }

    fn make_pool(&mut self, fstab: &Path) {
        let mut table = FIRST_LINE.to_owned();
        for member in MEMBERS {
            let device = self.add_disk(member.trim_start_matches("/mnt/"));
            run("mkfs.ext4", &["-q", &device]);
            fs::create_dir_all(member).unwrap();
            run("mount", &[&device, member]);
            let uuid = run("blkid", &["-p", "-s", "UUID", "-o", "value", &device]);
            table.push_str(&format!("UUID={uuid} {member} ext4 defaults,nofail 0 2\n"));
        }
        let source = MEMBERS.join(":");
        table.push_str(&format!(
            "{source}  {POOL}  fuse.mergerfs  allow_other,category.create=mfs,minfreespace=1M,x-systemd.requires=/mnt/hpt-one,x-systemd.requires=/mnt/hpt-two 0 0\n"
        ));
        fs::write(fstab, table).unwrap();
        fs::create_dir_all(POOL).unwrap();
        let options = "allow_other,category.create=mfs,minfreespace=1M";
        run("mergerfs", &["-o", options, &source, POOL]);
        run("chown", &["1000:1000", POOL]);
    }

    fn add_disk(&mut self, name: &str) -> String {
        let file = self.folder.join(format!("{name}.img"));
        fs::File::create(&file).unwrap().set_len(300 << 20).unwrap();
        let file = file.to_str().unwrap();
        let device = run("losetup", &["--find", "--partscan", "--show", file]);
        self.loops.push(device.clone());

        device
    }

    fn fstab(&self) -> String {
        fs::read_to_string(self.folder.join("fstab")).unwrap()
    }

    fn ask(&self, request: Request) -> Result<Response, AgentError> {
        let actor = Actor {
            username: Some("alice".to_owned()),
            client_address: "192.0.2.1".to_owned(),
        };
        let session = Session {
            id: 1,
            username: "alice".to_owned(),
        };
        match self
            .areas
            .handle(&actor, &session, AreaRequest::Storage(request))?
        {
            AreaResponse::Storage(response) => Ok(response),
            _ => panic!("expected an answer about storage"),
        }
    }

    fn overview(&self) -> Overview {
        let Ok(Response::Overview(overview)) = self.ask(Request::Overview) else {
            panic!("expected an overview");
        };

        overview
    }

    fn disk(&self, serial: &str) -> Disk {
        self.overview()
            .disks
            .into_iter()
            .find(|disk| disk.serial.as_deref() == Some(serial))
            .unwrap()
    }

    fn members(&self) -> Vec<String> {
        let pools = self.overview().pools;
        let pool = pools.iter().find(|pool| pool.mount_point == POOL).unwrap();

        pool.members
            .iter()
            .map(|member| member.path.clone())
            .collect()
    }

    fn locate(&self, path: &str) -> Vec<Location> {
        let request = Request::Locate {
            pool: POOL.to_owned(),
            path: path.to_owned(),
        };
        let Response::Locations(locations) = self.ask(request).unwrap() else {
            panic!("expected locations");
        };

        locations
    }

    fn prepare(&self, serial: &str, typed: &str) -> Result<Response, AgentError> {
        let name = self.disk(serial).name;
        assert!(name.starts_with("loop"), "{name} is not a test disk");

        self.ask(Request::PrepareDisk(PrepareDisk {
            disk: name,
            typed_serial: typed.to_owned(),
            name: "hpt-three".to_owned(),
            pool: Some(POOL.to_owned()),
        }))
    }

    fn assert_refused(&self, serial: &str, reason: &str) {
        let error = self.prepare(serial, serial).unwrap_err();
        assert!(format!("{error:?}").contains(reason), "{error:?}");
        assert!(self.overview().preparation.is_none());
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        for path in [RAID_POOL, RAID_MEMBER] {
            try_run("umount", &[path]);
            let _ = fs::remove_dir(path);
        }
        try_run("mdadm", &["--stop", RAID]);
        for path in [POOL, ADDED, MEMBERS[0], MEMBERS[1]] {
            try_run("umount", &[path]);
            let _ = fs::remove_dir(path);
        }
        for device in &self.loops {
            try_run("swapoff", &[device]);
            try_run("losetup", &["--detach", device]);
        }
        let _ = fs::remove_dir_all(&self.folder);
        try_run("systemctl", &["daemon-reload"]);
    }
}

fn change(create_policy: Option<&str>, minimum_free_bytes: Option<u64>) -> Request {
    Request::ChangePool {
        pool: POOL.to_owned(),
        change: PoolChange {
            create_policy: create_policy.map(str::to_owned),
            minimum_free_bytes,
        },
    }
}

fn check_settings(lab: &Lab) {
    let before = lab.fstab();
    lab.ask(change(Some("lus"), Some(20 << 20))).unwrap();
    let expected = before
        .replace("create=mfs", "create=lus")
        .replace("minfreespace=1M", "minfreespace=20M");
    assert_eq!(lab.fstab(), expected);
    let pools = lab.overview().pools;
    let pool = pools.iter().find(|pool| pool.mount_point == POOL).unwrap();
    assert_eq!(pool.create_policy, "lus");
    assert_eq!(pool.minimum_free_bytes, 20 << 20);

    lab.ask(change(Some("bogus"), None)).unwrap_err();
    lab.ask(change(None, Some(u64::MAX))).unwrap_err();
    assert_eq!(lab.fstab(), expected);
}

fn check_locate(lab: &Lab) {
    fs::write("/mnt/hpt-two/film", "film").unwrap();
    for path in ["/mnt/hpt-pool/film", "film"] {
        let locations = lab.locate(path);
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0].path, "/mnt/hpt-two/film");
    }
    let outside = Request::Locate {
        pool: POOL.to_owned(),
        path: "../etc/passwd".to_owned(),
    };
    lab.ask(outside).unwrap_err();
}

fn check_refusals(lab: &mut Lab) {
    lab.assert_refused("hpt-one", "is mounted at");

    let swap = lab.add_disk("hpt-swap");
    run("mkswap", &[&swap]);
    run("swapon", &[&swap]);
    lab.assert_refused("hpt-swap", "swap");

    let volume = lab.add_disk("hpt-lvm");
    run("pvcreate", &["--quiet", &volume]);
    let plan = lab.prepare("hpt-lvm", "hpt-lvm");
    if plan.is_ok() {
        // udev does not look into loop devices, so only the last check can see this.
        let error = finished(lab).unwrap();
        assert!(error.contains("LVM"), "{error}");
    }
    let signature = run("blkid", &["-p", "-s", "TYPE", "-o", "value", &volume]);
    assert_eq!(signature, "LVM2_member");
}

fn check_raid(lab: &mut Lab) {
    let halves = [lab.add_disk("hpt-half1"), lab.add_disk("hpt-half2")];
    let options = [
        "--create",
        RAID,
        "--run",
        "--level=1",
        "--metadata=1.2",
        "--raid-devices=2",
    ];
    let arguments: Vec<_> = options
        .into_iter()
        .chain(halves.iter().map(String::as_str))
        .collect();
    run("mdadm", &arguments);
    lab.assert_refused("hpt-half1", "is in use by md");

    run("mkfs.ext4", &["-q", RAID]);
    for folder in [RAID_MEMBER, RAID_POOL] {
        fs::create_dir_all(folder).unwrap();
    }
    run("mount", &[RAID, RAID_MEMBER]);
    run("mergerfs", &["-o", "allow_other", RAID_MEMBER, RAID_POOL]);

    let overview = lab.overview();
    for (path, is_safe) in [(POOL, false), (RAID_POOL, true)] {
        let mut pools = overview.pools.iter();
        let pool = pools.find(|pool| pool.mount_point == path).unwrap();
        assert_eq!(pool.has_redundancy, is_safe, "{path}");
    }
}

/// An unknown policy that somebody wrote into the file would crash the running pool.
fn check_broken_file(lab: &Lab) {
    let good = lab.fstab();
    let broken = good.replace("create=lus", "create=bogus");
    let path = lab.folder.join("fstab");
    fs::write(&path, &broken).unwrap();

    lab.ask(change(None, Some(30 << 20))).unwrap_err();

    assert_eq!(lab.fstab(), broken);
    assert_eq!(lab.members(), MEMBERS);
    fs::write(&path, good).unwrap();
}

fn finished(lab: &Lab) -> Option<String> {
    for _ in 0..300 {
        let preparation = lab.overview().preparation.unwrap();
        if preparation.is_finished {
            return preparation.error;
        }
        thread::sleep(Duration::from_millis(200));
    }

    panic!("the disk was not prepared in time");
}

fn check_preparing(lab: &mut Lab) {
    let device = lab.add_disk("hpt-new");
    run("mkfs.ext4", &["-q", "-L", "old", &device]);
    let before = lab.fstab();

    let error = lab.prepare("hpt-new", "hpt-other").unwrap_err();
    assert!(format!("{error:?}").contains("to confirm"), "{error:?}");
    let label = run("blkid", &["-p", "-s", "LABEL", "-o", "value", &device]);
    assert_eq!(label, "old");

    lab.prepare("hpt-new", "hpt-new").unwrap();
    assert_eq!(finished(lab), None);

    assert_eq!(lab.members(), [MEMBERS[0], MEMBERS[1], ADDED]);
    assert_eq!(fs::metadata(ADDED).unwrap().uid(), 1000);
    let after = lab.fstab();
    let lines: Vec<_> = before.lines().take(3).collect();
    assert_eq!(after.lines().take(3).collect::<Vec<_>>(), lines);
    assert!(after.contains(" /mnt/hpt-three ext4 defaults,nofail 0 2\n"));
    assert!(after.contains("x-systemd.requires=/mnt/hpt-three"));
    lab.prepare("hpt-new", "hpt-new").unwrap_err();
}

fn check_members(lab: &Lab) {
    fs::write("/mnt/hpt-three/kept", "kept").unwrap();
    assert!(fs::exists("/mnt/hpt-pool/kept").unwrap());
    let member = |path: &str| (POOL.to_owned(), path.to_owned());

    let (pool, path) = member(ADDED);
    lab.ask(Request::RemoveMember { pool, path }).unwrap();
    assert_eq!(lab.members(), MEMBERS);
    assert!(!lab.fstab().contains("x-systemd.requires=/mnt/hpt-three"));
    thread::sleep(KERNEL_CACHE);
    assert!(!fs::exists("/mnt/hpt-pool/kept").unwrap());
    assert!(fs::exists("/mnt/hpt-three/kept").unwrap());

    let (pool, path) = member(ADDED);
    lab.ask(Request::AddMember { pool, path }).unwrap();
    thread::sleep(KERNEL_CACHE);
    assert!(fs::exists("/mnt/hpt-pool/kept").unwrap());

    let (pool, path) = member("/");
    lab.ask(Request::AddMember { pool, path }).unwrap_err();
}

#[test]
#[ignore = "needs root and makes loop devices"]
fn the_whole_area_works_on_test_disks() {
    let mut lab = Lab::new();

    check_settings(&lab);
    check_locate(&lab);
    check_broken_file(&lab);
    check_raid(&mut lab);
    check_refusals(&mut lab);
    check_preparing(&mut lab);
    check_members(&lab);
    assert!(lab.fstab().starts_with(FIRST_LINE));
}
