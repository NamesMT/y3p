//! A real S3: Garage, which `tools/sync-lab` puts into `target/tools`. Without it, this does nothing:
//! `pnpm -F @local/app run test:services` gets it. `Y3P_GARAGE` can name another one.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs, thread};

use y3p_client::{Problem, S3Settings};
use y3p_sync::NewPlace;

use crate::tools::{Clock, Device, Folder, TYPED, Wire, done, is_whole, text};

struct Garage {
    child: Child,
    _folder: Folder,
    settings: S3Settings,
}

impl Drop for Garage {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn program() -> Option<PathBuf> {
    let usual = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/tools/garage-2.6.0/garage"
    );
    let program = env::var_os("Y3P_GARAGE").map_or_else(|| usual.into(), PathBuf::from);
    program.exists().then_some(program)
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

impl Garage {
    fn start(program: PathBuf) -> Self {
        let folder = Folder::new();
        let (api, rpc) = (free_port(), free_port());
        let path = folder.0.to_str().unwrap();
        let config = format!("{path}/garage.toml");
        let contents = format!(
            "metadata_dir = \"{path}/meta\"\n\
             data_dir = \"{path}/data\"\n\
             db_engine = \"sqlite\"\n\
             replication_factor = 1\n\
             rpc_bind_addr = \"127.0.0.1:{rpc}\"\n\
             rpc_public_addr = \"127.0.0.1:{rpc}\"\n\
             rpc_secret = \"{:064x}\"\n\
             [s3_api]\n\
             s3_region = \"garage\"\n\
             api_bind_addr = \"127.0.0.1:{api}\"\n",
            7
        );
        fs::write(&config, contents).unwrap();
        let (key_id, secret) = (format!("GK{:024x}", 5), format!("{:064x}", 6));
        let child = Command::new(program)
            .args(["-c", &config, "server", "--single-node", "--default-bucket"])
            .env("GARAGE_DEFAULT_ACCESS_KEY", &key_id)
            .env("GARAGE_DEFAULT_SECRET_KEY", &secret)
            .env("GARAGE_DEFAULT_BUCKET", "vaults")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self {
            child,
            _folder: folder,
            settings: S3Settings {
                address: text(&format!("http://127.0.0.1:{api}")),
                region: text("garage"),
                bucket: text("vaults"),
                folder: text("my/folder_1"),
                key_id: text(&key_id),
                secret: text(&secret),
                path_style: true,
            },
        }
    }
}

#[test]
fn two_devices_on_a_real_s3() {
    let Some(program) = program() else {
        println!("Garage is not there");
        return;
    };
    let garage = Garage::start(program);
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, _) = Device::first(&wire, &clock);
    let settings = &garage.settings;
    let mut tries = 0;
    while let Err(error) = first.on(|sync| sync.test_s3(settings)) {
        tries += 1;
        assert!(tries < 300, "{error:?}");
        thread::sleep(Duration::from_millis(100));
    }
    let wrong = S3Settings {
        secret: text("another"),
        ..settings.clone()
    };
    let refused = first.on(|sync| sync.test_s3(&wrong)).unwrap_err();
    assert_eq!(refused.problem(), Some(Problem::Refused));
    let wrong = S3Settings {
        region: text("eu-1"),
        ..settings.clone()
    };
    let refused = first.on(|sync| sync.test_s3(&wrong)).unwrap_err();
    assert_eq!(refused.problem(), Some(Problem::Region));

    first.add("a");
    let place = NewPlace::S3(settings.clone());
    let connected = first.on(|sync| sync.connect(place, TYPED));
    assert!(is_whole(&connected), "{connected:?}");
    let second = first.next("Second");
    second.add("b");
    second.synced();
    first.synced();
    assert_eq!(first.names(), ["a", "b"]);
    // Two copies of one device do not replace each other's file, if the service obeys.
    let copy = second.copy();
    copy.add("c");
    second.add("d");
    thread::scope(|scope| {
        scope.spawn(|| second.synced());
        scope.spawn(|| copy.synced());
    });
    for device in [&second, &copy, &first] {
        device.synced();
    }
    second.synced();
    for device in [&first, &second, &copy] {
        device.synced();
        assert_eq!(device.names(), ["a", "b", "c", "d"]);
    }
    let gone = [copy.device()].into();
    let removed = first.on(|sync| sync.remove_devices(&gone, None)).unwrap();
    assert!(done(removed).unread.is_empty());
    let stopped = first.on(|sync| sync.stop_everywhere(true, TYPED)).unwrap();
    assert_eq!(done(stopped).left, 0);
}
