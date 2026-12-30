use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use crate::store::Account;
use crate::values::VaultId;

/// The requests that wait for a change.
pub(crate) struct Waits {
    each: usize,
    each_account: usize,
    in_all: usize,
    list: Mutex<List>,
}

#[derive(Default)]
struct List {
    next: u64,
    /// In the order in which they came.
    waiting: BTreeMap<u64, Waiting>,
    stopped: bool,
}

struct Waiting {
    device: i64,
    account: Account,
    vault: VaultId,
    bell: Arc<Bell>,
}

#[derive(Default)]
struct Bell {
    rung: Notify,
    over: AtomicBool,
}

impl Bell {
    fn end(&self) {
        self.over.store(true, Ordering::Release);
        self.rung.notify_one();
    }
}

/// The place of one waiting request. It is free again when this is dropped.
pub(crate) struct Place {
    waits: Arc<Waits>,
    number: u64,
    bell: Arc<Bell>,
}

impl Waits {
    pub fn new(each: usize, each_account: usize, in_all: usize) -> Self {
        Self {
            each,
            each_account,
            in_all,
            list: Mutex::default(),
        }
    }

    fn list(&self) -> MutexGuard<'_, List> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives a request a place. One too many of a device ends the oldest one of it, and
    /// `None` says that there are too many of the account or in all.
    pub fn enter(self: &Arc<Self>, device: i64, account: Account, vault: VaultId) -> Option<Place> {
        let mut list = self.list();
        let mut own = list.waiting.iter().filter(|(_, one)| one.device == device);
        let oldest = own.next().map(|(number, _)| *number);
        // The oldest one is already counted.
        let too_many = own.count().saturating_add(1) >= self.each;
        if let Some(oldest) = oldest.filter(|_| too_many) {
            if let Some(one) = list.waiting.remove(&oldest) {
                one.bell.end();
            }
        } else if list.waiting.len() >= self.in_all
            || list
                .waiting
                .values()
                .filter(|one| one.account == account)
                .count()
                >= self.each_account
        {
            return None;
        }
        let number = list.next;
        list.next = number.saturating_add(1);
        let bell = Arc::new(Bell::default());
        if list.stopped {
            bell.end();
        }
        list.waiting.insert(
            number,
            Waiting {
                device,
                account,
                vault,
                bell: Arc::clone(&bell),
            },
        );
        Some(Place {
            waits: Arc::clone(self),
            number,
            bell,
        })
    }

    /// Something of these vaults changed.
    pub fn wake(&self, vaults: &[VaultId]) {
        for one in self.list().waiting.values() {
            if vaults.contains(&one.vault) {
                one.bell.rung.notify_one();
            }
        }
    }

    /// Something changed, and nobody knows where.
    pub fn wake_all(&self) {
        for one in self.list().waiting.values() {
            one.bell.rung.notify_one();
        }
    }

    /// Ends all, also those that come later.
    pub fn stop(&self) {
        let mut list = self.list();
        list.stopped = true;
        for one in list.waiting.values() {
            one.bell.end();
        }
    }
}

impl Place {
    /// Waits until something may have changed, also if that was before this call.
    pub async fn changed(&self) {
        self.bell.rung.notified().await;
    }

    /// Whether this request has to end.
    pub fn over(&self) -> bool {
        self.bell.over.load(Ordering::Acquire)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.waits.list().waiting.remove(&self.number);
    }
}
