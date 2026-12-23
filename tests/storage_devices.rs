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
    os::unix::fs::{FileExt, MetadataExt},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::Duration,
};

use homepanel_agent::{
    areas::{
        Areas, Dependencies,
        storage::{
            devices::{self, Scope},
            inventory::Inventory,
            target::{DiskIdentity, Target},
        },
    },
    audit::{self, Actor},
    database::Database,
    sessions::Session,
    work::WorkBoard,
};
use homepanel_protocol::{
    AgentError, AuditResult,
    areas::{
        AreaRequest, AreaResponse,
        storage::{Disk, Location, Overview, Pool, PoolChange, PrepareDisk, Request, Response},
    },
};
use rustix::fs::{XattrFlags, setxattr};
use tempfile::TempDir;

const POOL: &str = "/mnt/hpt-pool";
const MEMBERS: [&str; 2] = ["/mnt/hpt-one", "/mnt/hpt-two"];
const ADDED: &str = "/mnt/hpt-three";
const SPACED_FOLDER: &str = "/mnt/hpt space";
const SPACED_MEMBER: &str = "/mnt/hpt space/one";
const SPACED_ADDED: &str = "/mnt/hpt space/hpt-four";
const SPACED_POOL: &str = "/mnt/hpt-spaced-pool";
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
    database: Arc<Database>,
    work: WorkBoard,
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
        let dependencies = Dependencies::new(Arc::clone(&database), state.path());
        let work = dependencies.work.clone();
        let mut lab = Self {
            areas: Areas::new(dependencies),
            database,
            work,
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
        self.add_disk_in(&self.folder.clone(), name)
    }

    fn add_disk_in(&mut self, folder: &Path, name: &str) -> String {
        let file = folder.join(format!("{name}.img"));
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

        *overview
    }

    fn disk(&self, serial: &str) -> Disk {
        self.overview()
            .disks
            .into_iter()
            .find(|disk| disk.serial.as_deref() == Some(serial))
            .unwrap()
    }

    fn pool(&self, mount_point: &str) -> Pool {
        self.overview()
            .pools
            .into_iter()
            .find(|pool| pool.mount_point == mount_point)
            .unwrap()
    }

    fn members(&self) -> Vec<String> {
        self.pool(POOL)
            .members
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
        self.prepare_for(serial, typed, "hpt-three", POOL)
    }

    fn prepare_for(
        &self,
        serial: &str,
        typed: &str,
        name_of_disk: &str,
        pool: &str,
    ) -> Result<Response, AgentError> {
        let name = self.disk(serial).name;
        assert!(name.starts_with("loop"), "{name} is not a test disk");

        self.ask(Request::PrepareDisk(PrepareDisk {
            disk: name,
            typed_serial: typed.to_owned(),
            name: name_of_disk.to_owned(),
            pool: Some(pool.to_owned()),
        }))
    }

    /// What the audit log says about erasing disks, the oldest first.
    fn audited(&self) -> Vec<(String, AuditResult)> {
        let page = audit::list(&self.database.lock(), None, 0).unwrap();
        let about_disks = page
            .entries
            .into_iter()
            .filter(|entry| entry.target.contains("prepare the disk"))
            .map(|entry| (entry.target, entry.result));

        about_disks.rev().collect()
    }

    fn assert_allowed(&self, serial: &str) {
        assert_eq!(self.disk(serial).refusal, None);
    }

    fn assert_refused(&self, serial: &str, reason: &str) {
        let error = self.prepare(serial, serial).unwrap_err();
        assert!(format!("{error:?}").contains(reason), "{error:?}");
        assert!(
            self.overview()
                .preparation
                .is_none_or(|last| last.is_finished)
        );
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        for path in [SPACED_POOL, SPACED_ADDED, SPACED_MEMBER] {
            try_run("umount", &[path]);
            let _ = fs::remove_dir(path);
        }
        let _ = fs::remove_dir(SPACED_FOLDER);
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
    assert_eq!(overview.degraded_raids, []);

    run("mdadm", &[RAID, "--fail", &halves[1]]);
    let overview = lab.overview();
    assert_eq!(overview.degraded_raids.len(), 1);
    assert_eq!(overview.degraded_raids[0].missing_disks, 1);
    let pool = lab.pool(RAID_POOL);
    assert!(!pool.has_redundancy && pool.is_degraded);
    assert!(!lab.pool(POOL).is_degraded);
}

fn hash(path: &Path) -> String {
    let line = run("sha256sum", &[path.to_str().unwrap()]);

    line.split(' ').next().unwrap().to_owned()
}

fn identity_of(serial: &str) -> DiskIdentity {
    let disks = devices::read(Scope::TestDisks).unwrap();
    let disk = disks.iter().find(|disk| disk.serial() == Some(serial));

    DiskIdentity::of(disk.unwrap()).unwrap()
}

/// What a USB adapter does when it resets: the names stay, the disks behind them do not.
fn check_swapped_names(lab: &mut Lab) {
    let fstab = lab.folder.join("fstab");
    let read = || Inventory::read(Scope::TestDisks, &fstab).unwrap();
    let first = lab.add_disk("hpt-first");
    let other = lab.add_disk("hpt-other");
    run("mkfs.ext4", &["-q", &other]);
    let other_file = lab.folder.join("hpt-other.img");
    let first_file = lab.folder.join("hpt-first.img");
    let before = hash(&other_file);

    let identity = identity_of("hpt-first");
    let target = Target::hold(identity.clone()).unwrap();
    target.check(&read()).unwrap();
    let elsewhere = target.run("wipefs", &["--all", &other], &other, Duration::from_secs(9));
    assert!(elsewhere.unwrap_err().contains("another one"));

    // While the disk is held, its name does not become free.
    run("losetup", &["--detach", &first]);
    assert_ne!(run("losetup", &["--find"]), first);
    target.check(&read()).unwrap();

    // The same name and serial number with another size is another disk.
    fs::File::options()
        .write(true)
        .open(&first_file)
        .unwrap()
        .set_len(200 << 20)
        .unwrap();
    run("losetup", &["--set-capacity", &first]);
    assert!(target.check(&read()).is_err());
    drop(target);

    run("losetup", &["--detach", &other]);
    run("losetup", &[&first, other_file.to_str().unwrap()]);
    let error = Target::hold(identity).err().unwrap();
    assert!(error.contains("another one"), "{error}");
    assert_eq!(hash(&other_file), before);
}

fn check_twins(lab: &mut Lab) {
    let folder = lab.folder.join("second");
    fs::create_dir_all(&folder).unwrap();
    lab.add_disk("hpt-twin");
    lab.assert_allowed("hpt-twin");
    let twin = lab.add_disk_in(&folder, "hpt-twin");
    lab.assert_refused("hpt-twin", "same serial number");
    run("losetup", &["--detach", &twin]);
    lab.assert_allowed("hpt-twin");
}

/// An ext4 disk that a ZFS pool took over later. `blkid` finds nothing on it.
fn check_contradicting_signatures(lab: &mut Lab) {
    let device = lab.add_disk("hpt-zfs");
    run("mkfs.ext4", &["-q", &device]);
    let disk = fs::File::options().write(true).open(&device).unwrap();
    for block in 0..64 {
        let magic = 0x00ba_b10c_u64.to_le_bytes();
        disk.write_all_at(&magic, (128 + block) << 10).unwrap();
    }
    disk.sync_all().unwrap();
    drop(disk);
    let file = lab.folder.join("hpt-zfs.img");
    let before = hash(&file);
    let audited = lab.audited().len();

    lab.prepare("hpt-zfs", "hpt-zfs").unwrap();
    let error = finished(lab).unwrap();
    assert!(error.contains("a ZFS pool"), "{error}");
    assert!(error.contains("ext4, zfs_member"), "{error}");
    assert_eq!(hash(&file), before);
    // Nothing destructive began, so only the failure is recorded.
    let new = lab.audited().split_off(audited);
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].1, AuditResult::Failed);
}

/// Somebody added a member to the running pool only.
fn check_other_members(lab: &Lab) {
    let set_members = |value: &str| {
        let file = format!("{POOL}/.mergerfs");
        let name = "user.mergerfs.branches";
        setxattr(file, name, value.as_bytes(), XattrFlags::empty()).unwrap();
    };
    set_members(&format!("{}:{RAID_MEMBER}", MEMBERS.join(":")));
    let before = lab.fstab();

    let reason = lab.pool(POOL).read_only_reason.unwrap();
    assert!(reason.contains(RAID_MEMBER), "{reason}");
    lab.ask(change(None, Some(40 << 20))).unwrap_err();
    assert_eq!(lab.fstab(), before);
    assert_eq!(lab.members(), [MEMBERS[0], MEMBERS[1], RAID_MEMBER]);

    set_members(&MEMBERS.join(":"));
    assert_eq!(lab.pool(POOL).read_only_reason, None);
}

fn check_folder_with_space(lab: &mut Lab) {
    let device = lab.add_disk("hpt-spaced");
    run("mkfs.ext4", &["-q", &device]);
    fs::create_dir_all(SPACED_MEMBER).unwrap();
    fs::create_dir_all(SPACED_POOL).unwrap();
    run("mount", &[&device, SPACED_MEMBER]);
    run(
        "mergerfs",
        &["-o", "allow_other", SPACED_MEMBER, SPACED_POOL],
    );
    let uuid = run("blkid", &["-p", "-s", "UUID", "-o", "value", &device]);
    let table = format!(
        "{}UUID={uuid} /mnt/hpt\\040space/one ext4 defaults,nofail 0 2\n\
         /mnt/hpt\\040space/one {SPACED_POOL} fuse.mergerfs allow_other,x-systemd.requires=/mnt/hpt\\040space/one 0 0\n",
        lab.fstab()
    );
    fs::write(lab.folder.join("fstab"), table).unwrap();

    lab.add_disk("hpt-new-too");
    lab.prepare_for("hpt-new-too", "hpt-new-too", "hpt-four", SPACED_POOL)
        .unwrap();
    assert_eq!(finished(lab), None);

    assert!(
        lab.fstab()
            .contains(" /mnt/hpt\\040space/hpt-four ext4 defaults,nofail 0 2\n")
    );
    let members = lab.pool(SPACED_POOL).members;
    assert_eq!(members[1].path, SPACED_ADDED);
    assert!(members[1].is_mounted);
}

fn check_missing(lab: &Lab) {
    let pool = lab.pool(POOL);
    assert!(!pool.is_missing && pool.members.iter().all(|member| member.is_mounted));

    run("umount", &[ADDED]);
    let pool = lab.pool(POOL);
    assert!(!pool.is_missing);
    assert!(!pool.members[2].is_mounted);

    run("umount", &[POOL]);
    let pool = lab.pool(POOL);
    assert!(pool.is_missing && !pool.is_mounted);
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

    let updating = lab.work.begin_disruptive("installing updates").unwrap();
    let error = lab.prepare("hpt-new", "hpt-new").unwrap_err();
    assert!(format!("{error:?}").contains("installing updates"));
    drop(updating);

    let audited = lab.audited().len();
    lab.prepare("hpt-new", "hpt-new").unwrap();
    assert!(lab.work.begin_disruptive("restarting").is_err());
    assert_eq!(finished(lab), None);
    let new = lab.audited().split_off(audited);
    assert!(
        new[0]
            .0
            .starts_with("start to erase and prepare the disk loop")
    );
    assert!(new[1].0.starts_with("erase and prepare the disk loop"));
    assert_eq!(new.len(), 2);
    assert!(
        new.iter()
            .all(|(_, result)| *result == AuditResult::Succeeded)
    );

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
    check_other_members(&lab);
    check_refusals(&mut lab);
    check_twins(&mut lab);
    check_swapped_names(&mut lab);
    check_contradicting_signatures(&mut lab);
    check_preparing(&mut lab);
    check_members(&lab);
    check_folder_with_space(&mut lab);
    check_missing(&lab);
    assert!(lab.fstab().starts_with(FIRST_LINE));
}
