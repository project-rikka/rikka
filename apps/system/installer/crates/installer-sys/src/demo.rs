use std::{thread, time::Duration};

use installer_core::Catalog;
use rikka_backup::{Bundle, Configured, EXTENSION, Origin};
use rikka_nixos_layout::Module;

use crate::{
    backups::DRIVES,
    command::{Command, Output},
    error::{Error, Result},
    host::{Host, Mode},
    journal::Journal,
};

pub const DEMO_PASSPHRASE: &str = "rikka";

#[derive(Debug, Default)]
pub struct DemoHost {
    paced: bool,
    journal: Journal,
}

impl DemoHost {
    #[must_use]
    pub fn paced() -> Self {
        Self {
            paced: true,
            ..Self::default()
        }
    }

    fn pause(&self, millis: u64) {
        if self.paced {
            thread::sleep(Duration::from_millis(millis));
        }
    }
}

impl Host for DemoHost {
    fn execute(&self, command: &Command, on_line: &mut dyn FnMut(&str)) -> Result<Output> {
        self.journal.command(command);

        let script = script_for(command);
        let mut stdout = String::new();
        for line in script.text.lines() {
            self.pause(script.millis_per_line);
            on_line(line);
            stdout.push_str(line);
            stdout.push('\n');
        }
        if script.text.is_empty() {
            self.pause(script.millis_per_line);
        }

        Ok(Output {
            status: 0,
            stdout,
            stderr: String::new(),
        })
    }

    fn capture(&self, command: &Command) -> Result<String> {
        self.journal.command(command);
        Ok(script_for(command).text.to_owned())
    }

    fn exists(&self, path: &str) -> bool {
        path == "/sys/firmware/efi"
    }

    fn read(&self, path: &str) -> Result<String> {
        match path {
            "/proc/meminfo" => Ok("MemTotal:       32611256 kB\nMemFree:  1042320 kB\n".to_owned()),
            Catalog::INSTALLED => Ok(CATALOG.to_owned()),
            _ => Err(missing(path)),
        }
    }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>> {
        if !path.ends_with(&format!(".{EXTENSION}")) {
            return Err(missing(path));
        }
        self.pause(BACKUP_MILLIS);
        demo_backup()
            .seal(DEMO_PASSPHRASE)
            .map_err(|error| Error::Io {
                path: path.to_owned(),
                source: std::io::Error::other(error.to_string()),
            })
    }

    fn write(&self, path: &str, contents: &str, mode: u32) -> Result<()> {
        self.journal.write(path, contents, mode);
        Ok(())
    }

    fn mkdir(&self, path: &str, mode: u32) -> Result<()> {
        self.journal.mkdir(path, mode);
        Ok(())
    }

    fn which(&self, _tool: &str) -> bool {
        true
    }

    fn euid(&self) -> u32 {
        0
    }

    fn mode(&self) -> Mode {
        Mode::Demo
    }

    fn journal(&self) -> Vec<String> {
        self.journal.entries()
    }
}

fn missing(path: &str) -> Error {
    Error::Io {
        path: path.to_owned(),
        source: std::io::Error::from(std::io::ErrorKind::NotFound),
    }
}

const BACKUP_MILLIS: u64 = 600;

const DEMO_SYSTEM: &str = r#"{ ... }:

{
  networking.hostName = "laptop";
  time.timeZone = "Asia/Tokyo";
}
"#;

fn demo_backup() -> Bundle {
    Bundle {
        origin: Origin {
            host: "laptop".to_owned(),
            user: "eldo".to_owned(),
            home: "/home/eldo".to_owned(),
            created: 1_780_000_000,
        },
        modules: vec![Configured {
            module: Module::System,
            text: DEMO_SYSTEM.to_owned(),
        }],
        preferences: Vec::new(),
        files: Vec::new(),
        credentials: Vec::new(),
    }
}

struct Script {
    text: &'static str,
    millis_per_line: u64,
}

fn script_for(command: &Command) -> Script {
    let joined = command.args.join(" ");
    let (text, millis): (&str, u64) = match command.program.as_str() {
        "lsblk" => (LSBLK, 0),
        "sfdisk" if joined.ends_with("/dev/nvme0n1") => (SFDISK_NVME, 0),
        "sfdisk" if joined.ends_with("/dev/sdb") => (SFDISK_USB, 0),
        "udevadm" if joined.starts_with("info") => (UDEVADM, 0),
        "timedatectl" if joined.starts_with("show") => ("Asia/Tokyo", 0),
        "timedatectl" => (TIMEZONES, 0),
        "nixos-version" => ("26.05.20260830.9a1b2c3 (Yarara)", 0),
        "ip" => (
            "default via 192.168.1.1 dev enp0s31f6 proto dhcp metric 100",
            0,
        ),
        "find" if joined.starts_with(&format!("{DRIVES}/nvme0n1p3 ")) => (DEMO_BACKUP, 300),
        "nix" if joined.starts_with("--extra-experimental-features") => (FLAKE_LOCK, 1200),
        "nixos-install" => (NIXOS_INSTALL, 200),
        "nixos-generate-config" => ("", 900),
        "sgdisk" => ("The operation has completed successfully.", 250),
        "cryptsetup" if joined.starts_with("luksFormat") => ("", 2500),
        "cryptsetup" => ("", 700),
        "mkfs.btrfs" => (MKFS_BTRFS, 400),
        "mkfs.ext4" => (MKFS_EXT4, 400),
        "mkfs.fat" => ("mkfs.fat 4.2 (2021-01-31)", 150),
        "mkswap" => (
            "Setting up swapspace version 1, size = 8 GiB (8589930496 bytes)",
            200,
        ),
        _ => ("", 120),
    };

    Script {
        text,
        millis_per_line: millis,
    }
}

const DEMO_BACKUP: &str =
    "/run/rikka-installer/drives/nvme0n1p3/Users/eldo/Documents/laptop.rikka-backup";

const CATALOG: &str = r#"{"components": {
  "ade": {"name":"ADE","summary":"Talk to a language model about a project","offer":"offered","version":"0.4.8","installed":false},
  "base": {"name":"Rikka desktop","summary":"The compositor, shell, keyring, screen sharing and system services","offer":"required","version":"0.4.8","installed":true},
  "browser": {"name":"Browser","summary":"Browse the web","offer":"selected","version":"0.4.8","installed":false},
  "calculator": {"name":"Calculator","summary":"Do arithmetic","offer":"selected","version":"0.4.8","installed":false},
  "files": {"name":"Files","summary":"Browse the files on this computer","offer":"required","version":"0.4.8","installed":true},
  "music": {"name":"Music","summary":"Play music from your library and streaming services","offer":"selected","version":"0.4.8","installed":false},
  "paint": {"name":"Paint","summary":"Draw and edit pictures","offer":"selected","version":"0.4.8","installed":false},
  "remote": {"name":"Remote desktop server","summary":"Serves this session to Rikka Remote Viewer over QUIC","offer":"offered","version":"0.4.8","installed":false},
  "settings": {"name":"Settings","summary":"Change how this computer looks and works","offer":"required","version":"0.4.8","installed":true},
  "video-editor": {"name":"Video Editor","summary":"Edit videos on a timeline","offer":"selected","version":"0.4.8","installed":false}
}}"#;

const FLAKE_LOCK: &str = r#"warning: creating lock file "/mnt/etc/nixos/flake.lock":
* Added input 'nixpkgs':
    'github:NixOS/nixpkgs/9a1b2c3d4e5f60718293a4b5c6d7e8f901a2b3c4' (2026-08-30)"#;

const LSBLK: &str = r#"{
  "blockdevices": [
    {"name":"nvme0n1","path":"/dev/nvme0n1","size":512110190592,"model":"Samsung SSD 980 PRO 512GB","type":"disk","rm":false,"ro":false,"rota":false,"tran":"nvme","mountpoints":[null],"pttype":"gpt","fstype":null,"label":null,"log-sec":512,
     "children":[
       {"name":"nvme0n1p1","path":"/dev/nvme0n1p1","size":104857600,"model":null,"type":"part","rm":false,"ro":false,"rota":false,"tran":null,"mountpoints":[null],"pttype":"gpt","fstype":"vfat","label":"SYSTEM","log-sec":512},
       {"name":"nvme0n1p2","path":"/dev/nvme0n1p2","size":16777216,"model":null,"type":"part","rm":false,"ro":false,"rota":false,"tran":null,"mountpoints":[null],"pttype":"gpt","fstype":null,"label":null,"log-sec":512},
       {"name":"nvme0n1p3","path":"/dev/nvme0n1p3","size":322122547200,"model":null,"type":"part","rm":false,"ro":false,"rota":false,"tran":null,"mountpoints":[null],"pttype":"gpt","fstype":"ntfs","label":"Windows","log-sec":512},
       {"name":"nvme0n1p4","path":"/dev/nvme0n1p4","size":796917760,"model":null,"type":"part","rm":false,"ro":false,"rota":false,"tran":null,"mountpoints":[null],"pttype":"gpt","fstype":"ntfs","label":"Recovery","log-sec":512}
     ]},
    {"name":"sda","path":"/dev/sda","size":1000204886016,"model":"WDC WD10EZEX-08WN4A0","type":"disk","rm":false,"ro":false,"rota":true,"tran":"sata","mountpoints":[null],"pttype":null,"fstype":null,"label":null,"log-sec":512},
    {"name":"sdb","path":"/dev/sdb","size":31037849600,"model":"SanDisk Ultra Fit","type":"disk","rm":true,"ro":false,"rota":false,"tran":"usb","mountpoints":[null],"pttype":"dos","fstype":"iso9660","label":"nixos-minimal","log-sec":512,
     "children":[
       {"name":"sdb1","path":"/dev/sdb1","size":1073741824,"model":null,"type":"part","rm":true,"ro":false,"rota":false,"tran":null,"mountpoints":["/iso"],"pttype":"dos","fstype":"iso9660","label":"nixos-minimal","log-sec":512}
     ]},
    {"name":"zram0","path":"/dev/zram0","size":8589934592,"model":null,"type":"disk","rm":false,"ro":false,"rota":false,"tran":null,"mountpoints":["[SWAP]"]},
    {"name":"loop0","path":"/dev/loop0","size":1849688064,"model":null,"type":"loop","rm":false,"ro":true,"rota":false,"tran":null,"mountpoints":["/nix/.ro-store"]}
  ]
}"#;

const SFDISK_NVME: &str = r#"{
   "partitiontable": {
      "label": "gpt",
      "id": "5B1F3C2A-9E4D-4F61-8A7B-0C2D3E4F5A6B",
      "device": "/dev/nvme0n1",
      "unit": "sectors",
      "firstlba": 34,
      "lastlba": 1000215182,
      "sectorsize": 512,
      "partitions": [
         {"node": "/dev/nvme0n1p1", "start": 2048, "size": 204800, "type": "C12A7328-F81F-11D2-BA4B-00A0C93EC93B", "uuid": "0A1B2C3D-0001-4000-8000-000000000001", "name": "EFI system partition"},
         {"node": "/dev/nvme0n1p2", "start": 206848, "size": 32768, "type": "E3C9E316-0B5C-4DB8-817D-F92DF00215AE", "uuid": "0A1B2C3D-0002-4000-8000-000000000002", "name": "Microsoft reserved partition"},
         {"node": "/dev/nvme0n1p3", "start": 239616, "size": 629145600, "type": "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7", "uuid": "0A1B2C3D-0003-4000-8000-000000000003", "name": "Basic data partition"},
         {"node": "/dev/nvme0n1p4", "start": 629385216, "size": 1556480, "type": "DE94BBA4-06D1-4D40-A16A-BFD50179D6AC", "uuid": "0A1B2C3D-0004-4000-8000-000000000004", "attrs": "RequiredPartition"}
      ]
   }
}"#;

const SFDISK_USB: &str = r#"{
   "partitiontable": {
      "label": "dos",
      "id": "0x2f3a1b4c",
      "device": "/dev/sdb",
      "unit": "sectors",
      "sectorsize": 512,
      "partitions": [
         {"node": "/dev/sdb1", "start": 0, "size": 2097152, "bootable": true, "type": "0"}
      ]
   }
}"#;

const UDEVADM: &str = "\
P: /devices/pci0000:00/0000:00:02.0
E: DEVPATH=/devices/pci0000:00/0000:00:02.0
E: DRIVER=i915
E: PCI_CLASS=30000
E: PCI_ID=8086:5917
E: PCI_SLOT_NAME=0000:00:02.0
E: SUBSYSTEM=pci
E: ID_VENDOR_FROM_DATABASE=Intel Corporation
E: ID_MODEL_FROM_DATABASE=UHD Graphics 620

P: /devices/pci0000:00/0000:00:01.0/0000:01:00.0
E: DEVPATH=/devices/pci0000:00/0000:00:01.0/0000:01:00.0
E: DRIVER=nouveau
E: PCI_CLASS=30200
E: PCI_ID=10DE:2882
E: PCI_SLOT_NAME=0000:01:00.0
E: SUBSYSTEM=pci
E: ID_VENDOR_FROM_DATABASE=NVIDIA Corporation
E: ID_MODEL_FROM_DATABASE=AD107 [GeForce RTX 4060]

P: /devices/pci0000:00/0000:00:1f.3
E: DEVPATH=/devices/pci0000:00/0000:00:1f.3
E: DRIVER=snd_hda_intel
E: PCI_CLASS=40300
E: PCI_ID=8086:9D71
E: SUBSYSTEM=pci
E: ID_VENDOR_FROM_DATABASE=Intel Corporation
E: ID_MODEL_FROM_DATABASE=Sunrise Point-LP HD Audio";

const TIMEZONES: &str = "\
Africa/Cairo
Africa/Johannesburg
Africa/Lagos
Africa/Nairobi
America/Anchorage
America/Argentina/Buenos_Aires
America/Bogota
America/Chicago
America/Denver
America/Halifax
America/Los_Angeles
America/Mexico_City
America/New_York
America/Sao_Paulo
America/Toronto
America/Vancouver
Asia/Bangkok
Asia/Dubai
Asia/Ho_Chi_Minh
Asia/Hong_Kong
Asia/Jakarta
Asia/Jerusalem
Asia/Kathmandu
Asia/Kolkata
Asia/Manila
Asia/Riyadh
Asia/Seoul
Asia/Shanghai
Asia/Singapore
Asia/Taipei
Asia/Tehran
Asia/Tokyo
Australia/Brisbane
Australia/Melbourne
Australia/Perth
Australia/Sydney
Europe/Amsterdam
Europe/Athens
Europe/Berlin
Europe/Brussels
Europe/Bucharest
Europe/Budapest
Europe/Copenhagen
Europe/Dublin
Europe/Helsinki
Europe/Istanbul
Europe/Kyiv
Europe/Lisbon
Europe/London
Europe/Madrid
Europe/Moscow
Europe/Oslo
Europe/Paris
Europe/Prague
Europe/Rome
Europe/Stockholm
Europe/Vienna
Europe/Warsaw
Europe/Zurich
Pacific/Auckland
Pacific/Honolulu
UTC";

const MKFS_BTRFS: &str = "\
btrfs-progs v6.14
Label:              nixos
UUID:               6b3a1f0c-2e7d-4a9b-8c11-5d0e9f3a2b47
Node size:          16384
Sector size:        4096
Filesystem size:    476.14GiB";

const MKFS_EXT4: &str = "\
mke2fs 1.47.2 (1-Jan-2025)
Creating filesystem with 124862976 4k blocks and 31219712 inodes
Writing superblocks and filesystem accounting information: done";

const NIXOS_INSTALL: &str = "\
copying channel...
building the flake closure...
these 214 derivations will be built:
  /nix/store/8xq...-nixos-system-rikka-26.05.drv
these 1043 paths will be fetched (912.44 MiB download, 3204.11 MiB unpacked):
copying path '/nix/store/1v9...-linux-6.16.9' from 'https://cache.nixos.org'...
copying path '/nix/store/3kd...-systemd-258.4' from 'https://cache.nixos.org'...
copying path '/nix/store/7fp...-glibc-2.42' from 'https://cache.nixos.org'...
copying path '/nix/store/9ab...-networkmanager-1.54.0' from 'https://cache.nixos.org'...
copying path '/nix/store/b2c...-openssh-10.2p1' from 'https://cache.nixos.org'...
copying path '/nix/store/d4e...-git-2.52.0' from 'https://cache.nixos.org'...
building '/nix/store/f6g...-etc.drv'...
building '/nix/store/h8i...-initrd-linux-6.16.9.drv'...
building '/nix/store/j0k...-nixos-system-rikka-26.05.drv'...
copying 1043 paths to '/mnt'...
setting up /etc...
installing the boot loader...
Created \"/mnt/boot/EFI\"
Created \"/mnt/boot/EFI/systemd\"
Created \"/mnt/boot/EFI/BOOT\"
Created \"/mnt/boot/loader\"
Created \"/mnt/boot/loader/entries\"
Copied \"/nix/store/3kd...-systemd-258.4/lib/systemd/boot/efi/systemd-bootx64.efi\" to \"/mnt/boot/EFI/systemd/systemd-bootx64.efi\"
Random seed file /mnt/boot/loader/random-seed successfully written (32 bytes).
Created EFI boot entry \"Linux Boot Manager\".
installation finished!";
