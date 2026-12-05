use windows_system::{Reason, Requirement, Status};

use crate::support::{MODULE_DIRECTORY, Tree};

type Prepare = fn(&Tree);

fn missing(reason: Reason) -> Status {
    Status::Missing(reason)
}

#[test]
fn ready_system_meets_every_requirement() {
    let readiness = Tree::ready().readiness();
    for check in readiness.checks() {
        assert_eq!(check.status, Status::Ready, "{}", check.requirement.id());
    }
    assert_eq!(readiness.blockers().count(), 0);
}

#[test]
fn probing_reports_each_shortfall() {
    let cases: [(&str, Prepare, Requirement, Status); 18] = [
        (
            "device refuses the user",
            |tree| tree.deny("dev/ntsync"),
            Requirement::Ntsync,
            missing(Reason::NtsyncDenied),
        ),
        (
            "loadable ntsync module",
            |tree| {
                tree.remove("dev/ntsync");
                tree.write(
                    &format!("{MODULE_DIRECTORY}/modules.dep"),
                    "kernel/fs/fuse/fuse.ko.xz:\nkernel/drivers/misc/ntsync.ko.xz:\n",
                );
            },
            Requirement::Ntsync,
            missing(Reason::NtsyncNotLoaded),
        ),
        (
            "kernel without ntsync",
            |tree| {
                tree.remove("dev/ntsync");
                tree.write(
                    &format!("{MODULE_DIRECTORY}/modules.dep"),
                    "kernel/fs/fuse/fuse.ko.xz:\n",
                );
                tree.write(
                    &format!("{MODULE_DIRECTORY}/modules.builtin"),
                    "kernel/fs/ext4/ext4.ko\n",
                );
            },
            Requirement::Ntsync,
            missing(Reason::NtsyncUnsupported),
        ),
        (
            "unreadable module tree",
            |tree| tree.remove("dev/ntsync"),
            Requirement::Ntsync,
            missing(Reason::NtsyncNotLoaded),
        ),
        (
            "loaded module without device",
            |tree| {
                tree.remove("dev/ntsync");
                tree.write("sys/module/ntsync/refcnt", "0\n");
            },
            Requirement::Ntsync,
            Status::Unknown,
        ),
        (
            "old kernel lacks ntsync",
            |tree| {
                tree.remove("dev/ntsync");
                tree.write("proc/sys/kernel/osrelease", "6.12.9-zen1\n");
            },
            Requirement::Ntsync,
            missing(Reason::KernelTooOld {
                release: "6.12.9-zen1".to_owned(),
            }),
        ),
        (
            "old kernel",
            |tree| tree.write("proc/sys/kernel/osrelease", "6.13.12-arch1-1\n"),
            Requirement::Kernel,
            missing(Reason::KernelTooOld {
                release: "6.13.12-arch1-1".to_owned(),
            }),
        ),
        (
            "unparsable kernel release",
            |tree| tree.write("proc/sys/kernel/osrelease", "custom\n"),
            Requirement::Kernel,
            Status::Unknown,
        ),
        (
            "no graphics drivers",
            |tree| tree.remove("run/opengl-driver"),
            Requirement::VulkanDrivers,
            missing(Reason::GraphicsDriversMissing),
        ),
        (
            "no vulkan manifests",
            |tree| {
                tree.remove("run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json");
                tree.write("run/opengl-driver/share/vulkan/icd.d/README", "");
            },
            Requirement::VulkanDrivers,
            missing(Reason::VulkanDriversMissing),
        ),
        (
            "no 32-bit drivers",
            |tree| tree.remove("run/opengl-driver-32"),
            Requirement::Graphics32,
            missing(Reason::Graphics32Missing),
        ),
        (
            "user namespaces limited to zero",
            |tree| tree.write("proc/sys/user/max_user_namespaces", "0\n"),
            Requirement::UserNamespaces,
            missing(Reason::UserNamespacesDisabled),
        ),
        (
            "kernel without user namespaces",
            |tree| tree.remove("proc/sys/user/max_user_namespaces"),
            Requirement::UserNamespaces,
            missing(Reason::UserNamespacesUnsupported),
        ),
        (
            "unprivileged clones disabled",
            |tree| tree.write("proc/sys/kernel/unprivileged_userns_clone", "0\n"),
            Requirement::UserNamespaces,
            missing(Reason::UnprivilegedClonesDisabled),
        ),
        (
            "apparmor restricts user namespaces",
            |tree| {
                tree.write("proc/sys/kernel/unprivileged_userns_clone", "1\n");
                tree.write(
                    "proc/sys/kernel/apparmor_restrict_unprivileged_userns",
                    "1\n",
                );
            },
            Requirement::UserNamespaces,
            missing(Reason::AppArmorRestricted),
        ),
        (
            "gamescope without wrapper",
            |tree| {
                tree.remove("run/wrappers/bin/gamescope");
                tree.write("run/current-system/sw/bin/gamescope", "");
            },
            Requirement::GamescopeNice,
            missing(Reason::NoCapSysNice),
        ),
        (
            "gamescope installed without wrapper",
            |tree| {
                tree.remove("run/wrappers/bin/gamescope");
                tree.write("run/current-system/sw/bin/gamescope", "");
            },
            Requirement::Gamescope,
            Status::Ready,
        ),
        (
            "no gamescope",
            |tree| tree.remove("run/wrappers/bin/gamescope"),
            Requirement::Gamescope,
            missing(Reason::GamescopeMissing),
        ),
    ];
    for (name, prepare, requirement, expected) in cases {
        let tree = Tree::ready();
        prepare(&tree);
        assert_eq!(tree.readiness().status(requirement), &expected, "{name}");
    }
}

#[test]
fn missing_required_driver_blocks() {
    let tree = Tree::ready();
    tree.remove("run/opengl-driver");
    tree.remove("run/opengl-driver-32");
    let readiness = tree.readiness();
    let blockers: Vec<Requirement> = readiness
        .blockers()
        .map(|check| check.requirement)
        .collect();
    assert_eq!(blockers, [Requirement::VulkanDrivers]);
}
