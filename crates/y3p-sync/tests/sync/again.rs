//! What is cut off at any request can be done again, and nothing is lost.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::{env, thread};

use y3p_client::{Problem, Stopped, Typed};
use y3p_core::crypto::HashSetting;
use y3p_core::{Kit, Report};
use y3p_sync::{App, Error, JoinFrom, Joining, Left, Made, Move, NewPlace, Stop, Synced};

use crate::tools::{
    Clock, Device, Fault, Lab, PASSWORD, Server, TYPED, Wire, code_of, done, empty, is_whole,
    restored, text,
};

/// Somebody who tries again until it works: gets one step, and does it under the fault.
type Attempt<'a> = &'a dyn Fn(&Wire, &mut dyn FnMut() -> Result<(), Error>);

/// Plays this once for each request of the steps in it: that one is lost, or its answer. Usually only
/// one in `each`, and all of them if `EVERY_REQUEST` is in the environment.
fn at_every_request(each: usize, scene: impl Fn(Attempt<'_>) + Sync) {
    const AT_ONCE: usize = 8;
    let each = if env::var_os("EVERY_REQUEST").is_some() {
        1
    } else {
        each
    };
    for (first, fault) in [(0, Fault::CutBefore), (each / 2, Fault::CutAfter)] {
        for start in (first..).step_by(each * AT_ONCE) {
            let is_over = AtomicBool::new(false);
            thread::scope(|scope| {
                for number in (start..).step_by(each).take(AT_ONCE) {
                    let (scene, is_over) = (&scene, &is_over);
                    scope.spawn(move || {
                        scene(&|wire, step| {
                            let count = wire.fault_at(number, fault);
                            let mut tries = 0;
                            while let Err(error) = step() {
                                tries += 1;
                                let passes = error.problem().is_some();
                                assert!(passes && tries < 4, "{fault:?} {number}: {error:?}");
                            }
                            if count.load(Ordering::SeqCst) <= number {
                                is_over.store(true, Ordering::SeqCst);
                            }
                            wire.heal();
                        });
                    });
                }
            });
            if is_over.load(Ordering::SeqCst) {
                break;
            }
        }
    }
}

fn whole(synced: Result<Synced, Error>) -> Result<(), Error> {
    synced.map(|synced| assert!(matches!(synced, Synced::Synced { .. }), "{synced:?}"))
}

#[test]
fn connecting_and_joining() {
    at_every_request(1, |attempt| {
        let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
        let server = Server::start(&clock);
        let (first, _) = Device::first(&wire, &clock);
        first.add("a");
        let place = || server.place();
        let (folder, vaults) = empty(&clock);
        let app = App {
            vaults: &*vaults,
            http: &*wire,
            logins: &*wire,
        };
        let mut joining = None;
        let mut code = None;
        attempt(&wire, &mut || {
            // Each sync goes on with what was begun.
            let is_begun = first.on(|sync| sync.view())?.is_some();
            whole(if is_begun {
                first.sync()
            } else {
                first.on(|sync| sync.connect(place(), TYPED))
            })?;
            if code.is_none() {
                match first.on(|sync| sync.pairing(TYPED))? {
                    Made::Done(made) => code = Some(made),
                    Made::Not(synced) => panic!("{synced:?}"),
                }
            }
            let code = code.as_ref().unwrap();
            if !vaults.0.lock().unwrap().vaults()?.is_empty() {
                return Ok(());
            }
            if joining.is_none() {
                let from = JoinFrom::Pairing {
                    code: &code.code,
                    password: &code.password,
                };
                joining = Some(Joining::new(app, from)?);
            }
            let found = joining.as_mut().unwrap();
            let joined = found.join(TYPED, "Second", &Stop::default())?;
            assert_eq!(joined.vault.list().len(), 1);
            joining.take().unwrap().keep(joined)?;
            Ok(())
        });
        drop(folder);
        first.synced();
        // The one device, and no other that nobody knows.
        let devices = done(first.on(|sync| sync.devices()).unwrap());
        assert_eq!(devices.len(), 2);
    });
}

fn change_kit(device: &Device) -> Kit {
    let asked = device.vaults.0.lock().unwrap().ask(device.id).unwrap();
    let approval = asked.approve(TYPED).unwrap();
    device
        .change(|vault, env| vault.new_kit(env, approval, y3p_core::KitKind::Normal))
        .kit
}

/// A device was lost, and its vault is restored from a backup that is older than what the others have.
/// Its edits before it is connected reach them, and theirs reach it.
#[test]
fn a_restored_vault_goes_on_with_the_others() {
    let lab = Lab::start();
    for on_server in [true, false] {
        for with_code in [true, false] {
            at_every_request(3, |attempt| {
                let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
                let server = Server::start(&clock);
                let (first, kit) = Device::first(&wire, &clock);
                let (a, b) = (first.add("a"), first.add("b"));
                let settings = lab.settings(first.folder.name());
                let place = if on_server {
                    server.place()
                } else {
                    NewPlace::S3(settings.clone())
                };
                first.on(|sync| sync.connect(place, TYPED)).unwrap();
                let backup = first.saved();
                let second = first.next("Second");
                second.edit(b, "two");
                second.add("second");
                change_kit(&second);
                second.synced();
                drop(first);

                let back = restored(&wire, &clock, &backup, &kit);
                back.edit(a, "three");
                back.add("restored");
                let own = back.device();
                let code = second.pairing();
                // Only the last one counts.
                let plain = if with_code {
                    String::new()
                } else {
                    second_code(&second)
                };
                let from = match (with_code, on_server) {
                    (true, _) => JoinFrom::Pairing {
                        code: &code.code,
                        password: &code.password,
                    },
                    (false, true) => JoinFrom::Server {
                        address: &server.address,
                        code: &plain,
                    },
                    (false, false) => JoinFrom::S3(&settings),
                };
                attempt(&wire, &mut || {
                    let is_begun = back.on(|sync| sync.view())?.is_some();
                    whole(if is_begun {
                        back.sync()
                    } else {
                        back.on(|sync| sync.connect_again(from, TYPED))
                    })
                });
                back.synced();
                assert_eq!(back.device(), own);
                second.synced();
                for device in [&back, &second] {
                    assert_eq!(device.names(), ["a", "b", "restored", "second"]);
                    assert_eq!(device.password(a), "three");
                    assert_eq!(device.password(b), "two");
                }
                // The user has only the old kit, so that still opens it here.
                let old = back.vaults.0.lock().unwrap().pending(back.id).unwrap();
                assert!(old.kit);
                back.lock();
                back.unlock(Typed::Kit(code_of(&kit))).unwrap();
            });
        }
    }
}

/// A code that only says which vault it is for, like one from the command line of the server.
fn second_code(device: &Device) -> String {
    let code = device.pairing();
    let pairing = y3p_core::read_pairing(&code.code, &code.password).unwrap();
    match pairing.storage {
        y3p_core::Storage::Server { device_code, .. } => device_code.to_string(),
        _ => String::new(),
    }
}

#[test]
fn a_restored_vault_is_only_connected_to_its_own_place() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, kit) = Device::first(&wire, &clock);
    let back = restored(&wire, &clock, &first.saved(), &kit);
    let (other, _) = Device::first(&wire, &clock);
    other
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    let code = other.pairing();
    let from = JoinFrom::Pairing {
        code: &code.code,
        password: &code.password,
    };
    let wrong = Error::Client(y3p_client::Error::Core(y3p_core::Error::WrongPlace));
    let connected = back.on(|sync| sync.connect_again(from, TYPED));
    assert_eq!(connected.unwrap_err(), wrong);
    let settings = lab.settings("empty");
    let connected = back.on(|sync| sync.connect_again(JoinFrom::S3(&settings), TYPED));
    assert_eq!(connected.unwrap_err().problem(), Some(Problem::Gone));
    let plain = second_code(&other);
    let from = JoinFrom::Server {
        address: &server.address,
        code: &plain,
    };
    assert!(back.on(|sync| sync.connect_again(from, TYPED)).is_err());
    back.on(|sync| sync.give_up()).unwrap();
    assert!(back.on(|sync| sync.view()).unwrap().is_none());
}

/// Somebody at an open vault can have a copy of its file, in a storage of their own. They would get what
/// comes next.
#[test]
fn a_place_is_only_used_after_the_password() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, kit) = Device::first(&wire, &clock);
    let settings = lab.settings("theirs");
    let place = || NewPlace::S3(settings.clone());
    first.on(|sync| sync.connect(place(), TYPED)).unwrap();
    let back = restored(&wire, &clock, &first.saved(), &kit);
    let wrong = Typed::Password("wrong");
    let from = || JoinFrom::S3(&settings);
    let count = wire.fault_at(usize::MAX, Fault::None);
    assert!(back.on(|sync| sync.connect_again(from(), wrong)).is_err());
    assert!(first.on(|sync| sync.move_to(place(), wrong)).is_err());
    assert!(first.on(|sync| sync.pairing(wrong)).is_err());
    assert!(first.on(|sync| sync.update_code(None, wrong)).is_err());
    assert!(first.on(|sync| sync.stop_everywhere(false, wrong)).is_err());
    let login = y3p_sync::Login::S3 {
        key_id: text("key"),
        secret: text("secret"),
    };
    assert!(first.on(|sync| sync.change_login(login, wrong)).is_err());
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

/// On S3 a device can still save after it was removed. Nobody takes that over without being asked.
#[test]
fn a_removed_device_that_saves_again_needs_trust() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, _) = Device::first(&wire, &clock);
    let place = NewPlace::S3(lab.settings("trust"));
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let second = first.next("Second");
    second.synced();
    first.synced();
    let id = second.device();
    done(
        first
            .on(|sync| sync.remove_devices(&[id].into(), None))
            .unwrap(),
    );
    // It was offline, and does not read what others have before it saves.
    second.add("after");
    let own = y3p_sync::device_name(id);
    let (before, late) = (lab.objects("trust/"), second.saved());
    let file = before.iter().find(|name| name.contains(&own)).unwrap();
    lab.put(file, &late);
    let Ok(Synced::Synced { reports, .. }) = first.sync() else {
        panic!();
    };
    assert_eq!(reports, [Report::RemovedDeviceChanged(id)]);
    assert!(first.names().is_empty());
    first.on(|sync| {
        let mut question = sync.take_question().unwrap().unwrap();
        whole(sync.trust(&mut question, [id])).unwrap();
    });
    assert_eq!(first.names(), ["after"]);
}

/// An old place that is gone holds nothing up.
#[test]
fn the_old_place_can_be_gone() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    let place = NewPlace::S3(lab.settings("gone"));
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let second = first.next("Second");
    second.synced();
    first.synced();
    first
        .on(|sync| sync.move_to(server.place(), TYPED))
        .unwrap();
    let s3 = lab.s3.clone();
    wire.fault(move |request| {
        if request.url.starts_with(&s3) {
            Fault::CutBefore
        } else {
            Fault::None
        }
    });
    first.add("a");
    first.synced();
    let left = first.on(|sync| sync.leave_old(false, false));
    assert!(matches!(left, Ok(Left::Unread)), "{left:?}");
    let code = first.on(|sync| sync.update_code(Some(second.device()), TYPED));
    let code = done(code.unwrap());
    second.add("b");
    let update = second.on(|sync| sync.read_update(&code.code, &code.password));
    whole(second.on(|sync| sync.follow(&update.unwrap()))).unwrap();
    first.synced();
    assert_eq!(first.names(), ["a", "b"]);
    let left = first.on(|sync| sync.leave_old(false, true));
    assert!(matches!(left, Ok(Left::Left(None))), "{left:?}");
}

/// Some storage does not say that a file has changed.
#[test]
fn every_file_is_read_again_after_a_day() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    first.next("Second").synced();
    first.synced();
    let downloads = || {
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        wire.fault(move |request| {
            if request.method == "GET" && request.url.contains("/files/") {
                counted.fetch_add(1, Ordering::SeqCst);
            }
            Fault::None
        });
        first.synced();
        count.load(Ordering::SeqCst)
    };
    // The first device uploaded the merged vault. Read its own file back once.
    assert_eq!(downloads(), 1);
    assert_eq!(downloads(), 0);
    clock.advance(25 * 3_600_000);
    assert_eq!(downloads(), 2);
    assert_eq!(downloads(), 0);
}

/// Somebody removed the restored device. It hears so, and can only join as a new one. What it had stays
/// in an earlier copy.
#[test]
fn a_restored_device_that_was_removed_joins_as_a_new_one() {
    let lab = Lab::start();
    for on_server in [true, false] {
        let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
        let server = Server::start(&clock);
        let (first, kit) = Device::first(&wire, &clock);
        first.add("a");
        let place = if on_server {
            server.place()
        } else {
            NewPlace::S3(lab.settings("removed"))
        };
        first.on(|sync| sync.connect(place, TYPED)).unwrap();
        let back = restored(&wire, &clock, &first.saved(), &kit);
        let connect = || {
            let code = first.pairing();
            back.on(|sync| {
                let from = JoinFrom::Pairing {
                    code: &code.code,
                    password: &code.password,
                };
                sync.connect_again(from, TYPED)
            })
        };
        whole(connect()).unwrap();
        first.synced();
        back.add("only here");
        let old = back.device();
        let removed = first.on(|sync| sync.remove_devices(&[old].into(), None));
        let removed = done(removed.unwrap());
        assert!(removed.changed.is_empty() && removed.unread.is_empty());
        if on_server {
            assert_eq!(back.sync().unwrap_err().problem(), Some(Problem::Refused));
            back.on(|sync| sync.disconnect()).unwrap();
            assert_eq!(connect().unwrap_err().problem(), Some(Problem::Taken));
            assert!(back.on(|sync| sync.view()).unwrap().is_none());
        } else {
            let Ok(Synced::Stopped { why, .. }) = back.sync() else {
                panic!();
            };
            assert_eq!(why, Stopped::Removed);
        }
        let code = first.pairing();
        let from = JoinFrom::Pairing {
            code: &code.code,
            password: &code.password,
        };
        let mut joining = Joining::new(back.app(), from).unwrap();
        let joined = joining.join(TYPED, "New", &Stop::default()).unwrap();
        joining.keep(joined).unwrap();
        back.synced();
        assert_ne!(back.device(), old);
        assert_eq!(back.names(), ["a"]);
        let client = back.vaults.0.lock().unwrap();
        let copies = client.copies(back.id).unwrap();
        assert!(
            copies
                .iter()
                .any(|copy| copy.before == Some(y3p_client::Before::Damage))
        );
    }
}

#[test]
fn removing_a_device() {
    let lab = Lab::start();
    for on_server in [true, false] {
        at_every_request(3, |attempt| {
            let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
            let server = Server::start(&clock);
            let (first, _) = Device::first(&wire, &clock);
            let place = if on_server {
                server.place()
            } else {
                let folder = first.folder.name();
                NewPlace::S3(lab.settings(folder))
            };
            first.on(|sync| sync.connect(place, TYPED)).unwrap();
            let second = first.next("Second");
            let third = first.next("Third");
            third.synced();
            second.add("its last");
            second.synced();
            second.add("never uploaded");
            let id = second.device();
            attempt(&wire, &mut || {
                let removed = done(first.on(|sync| sync.remove_devices(&[id].into(), None))?);
                assert!(removed.changed.is_empty());
                Ok(())
            });
            first.synced();
            third.synced();
            for device in [&first, &third] {
                assert_eq!(device.names(), ["its last"]);
            }
            let is_over = match second.sync() {
                Ok(Synced::Stopped { why, .. }) => !on_server && why == Stopped::Removed,
                Err(error) => on_server && error.problem() == Some(Problem::Refused),
                Ok(_) => false,
            };
            assert!(is_over);
            let left = done(first.on(|sync| sync.devices()).unwrap());
            assert_eq!(left.len(), 2);
            assert!(left.iter().all(|device| device.id != id));
        });
    }
}

/// From our server to S3 or the other way, with a device that had something in the old place.
#[test]
fn moving_to_another_storage() {
    let lab = Lab::start();
    for to_server in [false, true] {
        at_every_request(7, |attempt| {
            let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
            let server = Server::start(&clock);
            let (first, _) = Device::first(&wire, &clock);
            let folder = first.folder.name();
            let s3 = || NewPlace::S3(lab.settings(folder));
            let (from, to): (&dyn Fn() -> _, &dyn Fn() -> _) = if to_server {
                (&s3, &|| server.place())
            } else {
                (&|| server.place(), &s3)
            };
            first.on(|sync| sync.connect(from(), TYPED)).unwrap();
            let second = first.next("Second");
            second.add("before");
            second.synced();
            second.add("not uploaded");
            let address_of = |device: &Device| {
                let view = device.on(|sync| sync.view()).unwrap();
                view.unwrap().state.address
            };
            let before = address_of(&first);
            let (mut code, mut is_left) = (None, false);
            attempt(&wire, &mut || {
                if address_of(&first) == before {
                    match first.on(|sync| sync.move_to(to(), TYPED))? {
                        Move::Moved(Synced::Synced { .. }) => {}
                        // A person looks at what it says, and tries again.
                        Move::Here(_) => return Err(Problem::Busy.into()),
                        other => panic!("{other:?}"),
                    }
                }
                let id = second.device();
                if code.is_none() {
                    let made = first.on(|sync| sync.update_code(Some(id), TYPED))?;
                    code = Some(done(made));
                }
                let code = code.as_ref().unwrap();
                let update = second.on(|sync| sync.read_update(&code.code, &code.password))?;
                if !update.is_same {
                    whole(second.on(|sync| sync.follow(&update)))?;
                }
                whole(second.sync())?;
                whole(first.sync())?;
                if !is_left {
                    match first.on(|sync| sync.leave_old(true, false))? {
                        Left::Left(_) => is_left = true,
                        Left::Waiting => return Err(Problem::Busy.into()),
                        other => panic!("{other:?}"),
                    }
                }
                Ok(())
            });
            second.synced();
            first.synced();
            for device in [&first, &second] {
                assert_eq!(device.names(), ["before", "not uploaded"]);
                let view = device.on(|sync| sync.view()).unwrap().unwrap();
                assert!(view.state.old.is_none());
                assert_ne!(view.state.address, before);
            }
            if to_server {
                assert!(lab.objects(&format!("{folder}/")).is_empty());
            }
        });
    }
}

/// Who has not followed yet hears that the vault has moved, and what it saved in the old place comes
/// along.
#[test]
fn what_is_saved_in_the_old_place_comes_along() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    let place = NewPlace::S3(lab.settings("old"));
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let second = first.next("Second");
    second.synced();
    first.synced();
    let to = NewPlace::S3(lab.settings("old"));
    let same = first.on(|sync| sync.move_to(to, TYPED));
    assert!(matches!(same, Ok(Move::Same)));
    let moved = first.on(|sync| sync.move_to(server.place(), TYPED));
    assert!(matches!(moved, Ok(Move::Moved(Synced::Synced { .. }))));
    second.add("late");
    let Ok(Synced::Stopped { why, .. }) = second.sync() else {
        panic!();
    };
    assert_eq!(why, Stopped::Moved);
    let left = first.on(|sync| sync.leave_old(true, false));
    assert!(matches!(left, Ok(Left::Waiting)));
    // A code for anybody would let anybody in.
    assert!(first.on(|sync| sync.update_code(None, TYPED)).is_err());
    let code = first.on(|sync| sync.update_code(Some(second.device()), TYPED));
    let code = done(code.unwrap());
    let update = second.on(|sync| sync.read_update(&code.code, &code.password));
    whole(second.on(|sync| sync.follow(&update.unwrap()))).unwrap();
    first.synced();
    assert_eq!(first.names(), ["late"]);
    let left = first.on(|sync| sync.leave_old(true, false));
    assert!(matches!(left, Ok(Left::Left(Some(0)))), "{left:?}");
    assert!(lab.objects("old/").is_empty());
}

#[test]
fn a_new_key_of_the_same_storage() {
    let lab = Lab::start();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (first, _) = Device::first(&wire, &clock);
    let place = NewPlace::S3(lab.settings("keys"));
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let second = first.next("Second");
    second.synced();
    let login = y3p_sync::Login::S3 {
        key_id: text("newkey"),
        secret: text("newsecret"),
    };
    whole(first.on(|sync| sync.change_login(login, TYPED))).unwrap();
    let code = done(first.on(|sync| sync.update_code(None, TYPED)).unwrap());
    let update = second
        .on(|sync| sync.read_update(&code.code, &code.password))
        .unwrap();
    assert!(update.is_same);
    let wrong = first.on(|sync| sync.follow(&update));
    assert_eq!(wrong.unwrap_err(), Error::Changed);
    whole(second.on(|sync| sync.follow(&update))).unwrap();
    let stale = second.on(|sync| sync.follow(&update));
    assert_eq!(stale.unwrap_err(), Error::Changed);
    wire.fault(|request| {
        let login = request
            .headers
            .iter()
            .find(|(name, _)| *name == "authorization");
        assert!(login.unwrap().1.contains("Credential=newkey/"));
        Fault::None
    });
    second.synced();
    first.synced();
}

#[test]
fn stopping_for_all() {
    let lab = Lab::start();
    for on_server in [true, false] {
        at_every_request(2, |attempt| {
            let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
            let server = Server::start(&clock);
            let (first, _) = Device::first(&wire, &clock);
            let folder = first.folder.name();
            let place = if on_server {
                server.place()
            } else {
                NewPlace::S3(lab.settings(folder))
            };
            first.on(|sync| sync.connect(place, TYPED)).unwrap();
            let second = first.next("Second");
            second.add("last");
            second.synced();
            attempt(&wire, &mut || {
                if first.on(|sync| sync.view())?.is_none() {
                    return Ok(());
                }
                let stopped = first.on(|sync| sync.stop_everywhere(true, TYPED))?;
                assert_eq!(done(stopped).left, 0);
                Ok(())
            });
            assert_eq!(first.names(), ["last"]);
            assert!(first.on(|sync| sync.view()).unwrap().is_none());
            assert!(lab.objects(&format!("{folder}/")).is_empty());
            if on_server {
                assert_eq!(second.sync().unwrap_err().problem(), Some(Problem::Refused));
            }
        });
    }
}

/// The other devices got it from one that the user set up with a new password.
#[test]
fn a_new_password_reaches_the_others() {
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let (first, _) = Device::first(&wire, &clock);
    first
        .on(|sync| sync.connect(server.place(), TYPED))
        .unwrap();
    let second = first.next("Second");
    second.synced();
    let asked = first.vaults.0.lock().unwrap().ask(first.id).unwrap();
    let approval = asked.approve(TYPED).unwrap();
    first.change(|vault, env| {
        vault.change_password(env, approval, "another one", HashSetting::LowMemory)
    });
    first.synced();
    second.synced();
    second.lock();
    second.unlock(Typed::Password(PASSWORD)).unwrap();
    // It is enough to let another device in, with the new one.
    let code = second.pairing();
    let from = JoinFrom::Pairing {
        code: &code.code,
        password: &code.password,
    };
    assert!(Device::join(&wire, &clock, from, TYPED, "Third").is_err());
    let code = second.pairing();
    let from = JoinFrom::Pairing {
        code: &code.code,
        password: &code.password,
    };
    let typed = Typed::Password("another one");
    let third = Device::join(&wire, &clock, from, typed, "Third").unwrap();
    assert!(is_whole(&third.sync()));
}
