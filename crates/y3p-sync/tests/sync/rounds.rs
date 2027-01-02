//! What one or two devices do on a network that works.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use y3p_client::{Problem, StorageKind, Typed};
use y3p_core::{Answer, EntryId, Report};
use y3p_sync::{Cloud, Error, JoinFrom, NewPlace, Stop, Synced, Syncing, wrong_setting};

use crate::tools::{
    Clock, Device, Fault, Lab, NOW, PASSWORD, Server, TYPED, Wire, account, code_of, is_whole, text,
};

pub const WRONG: Error = Error::Client(y3p_client::Error::Core(y3p_core::Error::WrongCredential));

#[test]
fn devices_on_our_server_have_the_same() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    first.add("a");
    assert!(matches!(first.sync(), Ok(Synced::Off)));
    // Nothing leaves before the password is right.
    let wrong = first.on(|sync| sync.connect(server.place(), Typed::Password("wrong")));
    assert_eq!(wrong.unwrap_err(), WRONG);
    assert!(first.on(|sync| sync.view()).unwrap().is_none());
    let synced = first.on(|sync| sync.connect(server.place(), TYPED));
    assert!(is_whole(&synced), "{synced:?}");
    let view = first.on(|sync| sync.view()).unwrap().unwrap();
    assert_eq!(view.state.kind, StorageKind::Server);
    assert_eq!(view.state.address, server.address);
    assert!(view.state.is_read_back() && !view.state.is_new);

    let code = first.pairing();
    let from = JoinFrom::Pairing {
        code: &code.code,
        password: &code.password,
    };
    let second = Device::join(&wire, &clock, from, TYPED, "Second").unwrap();
    assert_eq!(second.names(), ["a"]);
    second.synced();
    let b = second.add("b");
    let a = first.add("c");
    first.synced();
    second.synced();
    first.synced();
    for device in [&first, &second] {
        assert_eq!(device.names(), ["a", "b", "c"]);
    }
    // At the same time
    first.edit(b, "two");
    second.edit(a, "three");
    second.synced();
    first.synced();
    second.synced();
    for device in [&first, &second] {
        assert_eq!(device.password(a), "three");
        assert_eq!(device.password(b), "two");
    }
}

#[test]
fn a_wrong_password_needs_no_new_code() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, kit) = Device::first(&wire, &clock);
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    let code = first.pairing();
    let (folder, vaults) = crate::tools::empty(&clock);
    let app = y3p_sync::App {
        vaults: &*vaults,
        http: &*wire,
        logins: &*wire,
    };
    let from = JoinFrom::Pairing {
        code: &code.code,
        password: &code.password,
    };
    let mut joining = y3p_sync::Joining::new(app, from).unwrap();
    assert_eq!(joining.preview().vault, Some(first.id));
    assert_eq!(joining.preview().address, server.address);
    let stop = Stop::default();
    let wrong = joining.join(Typed::Password("wrong"), "Second", &stop);
    assert_eq!(wrong.err(), Some(WRONG));
    let joined = joining.join(Typed::Kit(code_of(&kit)), "Second", &stop);
    assert_eq!(joining.keep(joined.unwrap()), Ok(first.id));
    drop(folder);

    // The code is used up, and somebody else cannot use it.
    let again = Device::join(&wire, &clock, from, TYPED, "Third");
    assert_eq!(again.err().unwrap().problem(), Some(Problem::Code));
}

#[test]
fn joins_everywhere_with_only_the_kit() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::with_clouds(&lab)), Clock::default());
    let settings = lab.settings("y3p");
    for storage in 0..3 {
        let (first, kit) = Device::first(&wire, &clock);
        // Another vault in the same place
        let (other, _) = Device::first(&wire, &clock);
        other.add("other");
        first.add("a");
        let drive = account(Cloud::GoogleDrive);
        let one_drive = account(Cloud::OneDrive);
        for device in [&other, &first] {
            let place = match storage {
                0 => NewPlace::S3(settings.clone()),
                1 => NewPlace::Cloud(&drive),
                _ => NewPlace::Cloud(&one_drive),
            };
            let synced = device.on(|sync| sync.connect(place, TYPED));
            assert!(is_whole(&synced), "{synced:?}");
        }
        // The login ends, and the app gives a new one.
        let (token, wanted) = (format!("token-{storage}"), wire.token.lock().unwrap().1);
        lab.set(&serde_json::json!({ "tokens": [token] }));
        *wire.token.lock().unwrap() = (token, wanted);
        let from = match storage {
            0 => JoinFrom::S3(&settings),
            1 => JoinFrom::Cloud(&drive),
            _ => JoinFrom::Cloud(&one_drive),
        };
        let without_secret = Device::join(&wire, &clock, from, TYPED, "Second");
        assert!(without_secret.is_err());
        let typed = Typed::Kit(code_of(&kit));
        let second = Device::join(&wire, &clock, from, typed, "Second").unwrap();
        assert_eq!(second.id, first.id);
        second.add("b");
        second.synced();
        first.synced();
        assert_eq!(first.names(), ["a", "b"]);
        // And with a code
        let third = first.next("Third");
        third.synced();
        assert_eq!(third.names(), ["a", "b"]);
        let (strange, other_kit) = Device::first(&wire, &clock);
        drop(strange);
        let typed = Typed::Kit(code_of(&other_kit));
        let unknown = Device::join(&wire, &clock, from, typed, "Fourth");
        assert_eq!(unknown.err(), Some(WRONG));
    }
}

#[test]
fn says_what_is_wrong_with_an_s3() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, _) = Device::first(&wire, &clock);
    let right = lab.settings("y3p");
    assert_eq!(wrong_setting(&right), None);
    assert_eq!(first.on(|sync| sync.test_s3(&right)), Ok(()));
    assert!(lab.objects("").is_empty());
    let mut wrong = right.clone();
    wrong.bucket = text("another");
    let problem = first.on(|sync| sync.test_s3(&wrong)).unwrap_err();
    assert_eq!(problem.problem(), Some(Problem::Gone));
    // What can't be used is not saved.
    let connected = first.on(|sync| sync.connect(NewPlace::S3(wrong), TYPED));
    assert!(connected.is_err());
    assert!(first.on(|sync| sync.view()).unwrap().is_none());
}

/// Another vault of the same person needs no invite.
#[test]
fn a_second_vault_goes_to_the_server_of_the_first() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    let (vault, _) = crate::tools::new_vault(&clock, "First");
    let id = first.vaults.0.lock().unwrap().keep(vault).unwrap();
    let stop = Stop::default();
    let second = Syncing::new(first.app(), id, &stop).unwrap();
    let like = || NewPlace::Like(first.id);
    assert!(matches!(
        second.connect(like(), TYPED),
        Err(Error::NotSynced)
    ));
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    assert!(is_whole(&second.connect(like(), TYPED)));
    // Somebody locks the first one.
    first.lock();
    assert!(is_whole(&second.sync(NOW)));
}

#[test]
fn a_vault_that_is_locked_ends_the_sync_and_loses_nothing() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    let second = first.next("Second");
    second.synced();
    for method in ["GET", "PUT"] {
        second.add(method);
        second.synced();
        first.add(&format!("own {method}"));
        let vaults = Arc::clone(&first.vaults);
        let (id, was) = (first.id, Arc::new(AtomicBool::new(false)));
        wire.fault(move |request| {
            if request.method == method && !was.swap(true, Ordering::SeqCst) {
                vaults.0.try_lock().unwrap().lock(id);
            }
            Fault::None
        });
        let ended = first.sync().unwrap_err();
        assert_eq!(ended, Error::Client(y3p_client::Error::NotOpen));
        wire.heal();
        first.unlock(Typed::Password(PASSWORD)).unwrap();
        first.synced();
        second.synced();
        assert_eq!(first.names(), second.names());
    }
    assert_eq!(first.names(), ["GET", "PUT", "own GET", "own PUT"]);
}

#[test]
fn stops_between_two_requests() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    first.add("a");
    let stop = Stop::default();
    let (stopped, count) = (stop.clone(), wire.fault_at(usize::MAX, Fault::None));
    wire.fault(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        stopped.stop();
        Fault::None
    });
    let syncing = Syncing::new(first.app(), first.id, &stop).unwrap();
    assert!(matches!(syncing.sync(NOW), Err(Error::Stopped)));
    wire.heal();
    first.synced();
}

/// Whoever removes much with one sync is asked, or somebody could empty the vault through one device.
#[test]
fn asks_before_many_entries_go() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, _) = Device::first(&wire, &clock);
    let all: Vec<EntryId> = (0..12)
        .map(|number| first.add(&format!("{number:02}")))
        .collect();
    let place = NewPlace::S3(lab.settings("y3p"));
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let second = first.next("Second");
    second.synced();
    for id in &all {
        second.change(|vault, env| {
            vault.trash(env, *id)?;
            vault.erase(env, *id)
        });
    }
    second.synced();

    let Ok(Synced::Ask { entries, .. }) = first.sync() else {
        panic!();
    };
    assert_eq!(entries.len(), 12);
    assert_eq!(first.names().len(), 12);
    first.on(|sync| {
        let mut question = sync.take_question().unwrap().unwrap();
        assert!(sync.take_question().unwrap().is_none());
        // Even with the same vault, the other device does not hold this lock.
        let wrong = second.on(|other| other.answer(&mut question, []));
        assert_eq!(wrong.unwrap_err(), Error::Changed);
        // Nobody gets ahead of whoever asks.
        let Ok(Synced::Ask { entries, .. }) = sync.sync(NOW) else {
            panic!();
        };
        assert!(entries.is_empty());
        let Ok(Synced::Ask { entries, .. }) = sync.answer(&mut question, []) else {
            panic!();
        };
        let answers = entries.iter().enumerate().map(|(at, (id, removal))| {
            let answer = if at < 5 { Answer::Keep } else { Answer::Accept };
            (*id, *removal, answer)
        });
        let synced = sync.answer(&mut question, answers.collect::<Vec<_>>());
        assert!(is_whole(&synced), "{synced:?}");
    });
    assert_eq!(first.names().len(), 5);
    second.synced();
    assert_eq!(second.names(), first.names());
}

/// A computer that was copied with all its files: both go on, as two devices.
#[test]
fn a_copy_of_a_device_becomes_another_one() {
    let lab = Lab::start();
    for on_server in [true, false] {
        let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
        let server = Server::start(&clock);
        let (first, _) = Device::first(&wire, &clock);
        let place = if on_server {
            server.place()
        } else {
            NewPlace::S3(lab.settings("copies"))
        };
        first.on(|sync| sync.connect(place, TYPED)).unwrap();
        let copy = first.copy();
        first.add("a");
        first.synced();
        copy.add("b");
        copy.synced();
        assert_ne!(copy.device(), first.device());
        first.synced();
        assert_eq!(first.names(), ["a", "b"]);
        assert_eq!(copy.names(), ["a", "b"]);
    }
}

#[test]
fn says_what_the_storage_lost_and_gives_it_again() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, _) = Device::first(&wire, &clock);
    let place = NewPlace::S3(lab.settings("y3p"));
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let second = first.next("Second");
    second.synced();
    first.synced();
    let objects = lab.objects("y3p/");
    assert_eq!(objects.len(), 2);
    let own = y3p_sync::device_name(second.device());
    let file = objects.iter().find(|name| name.contains(&own)).unwrap();
    assert!(lab.lose(file));
    let Ok(Synced::Synced { reports, .. }) = first.sync() else {
        panic!();
    };
    assert_eq!(reports, [Report::Missing(second.device())]);
    let notes = || first.on(|sync| sync.view()).unwrap().unwrap().state.notes;
    assert_eq!(notes().shown.len(), 1);
    first
        .on(|sync| sync.dismiss(y3p_sync::NoteKind::Missing))
        .unwrap();
    first.synced();
    assert!(notes().shown.is_empty());
    second.synced();
    assert_eq!(lab.objects("y3p/").len(), 2);
    first.synced();
    assert!(notes().hidden.is_empty());
}

/// With a cursor, the server answers as soon as somebody has saved something.
#[test]
fn our_server_says_when_something_changed() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    assert!(first.on(|sync| sync.changed(None)).unwrap().is_none());
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    let second = first.next("Second");
    second.synced();
    let cursor = first.on(|sync| sync.changed(None)).unwrap().unwrap();
    let later = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| first.on(|sync| sync.changed(Some(&cursor))));
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!waiting.is_finished());
        second.add("a");
        second.synced();
        waiting.join().unwrap()
    });
    assert_ne!(later.unwrap().unwrap(), cursor);
}
