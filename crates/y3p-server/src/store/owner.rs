//! What the owner of the server can do, beside the running server.

use rusqlite::{Connection, ToSql, params};

use super::{CODE, OWNER, Step, Store, UNUSED, device_to_end};
use crate::Error;
use crate::config::{Limits, NAMED, Named};
use crate::values::{DeviceId, Hash, VaultId, encode};

/// How sizes are written.
const KIB: &str = "format('%,d KiB', (coalesce(sum(files.size), 0) + 1023) / 1024)";

/// Takes over what the owner changed.
pub(super) fn read_limits(connection: &Connection, limits: &mut Limits) -> Result<(), Error> {
    let mut statement = connection.prepare("SELECT name, value FROM limits")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        if let Some(named) = NAMED.iter().find(|named| named.name == name) {
            named.set(limits, row.get(1)?);
        }
    }
    Ok(())
}

/// What the owner saw before a question.
pub(crate) struct Shown {
    pub text: String,
    /// The number of the first device of each vault. No other vault ever has it, also if a vault
    /// is deleted and one with the same id is made.
    vaults: Vec<i64>,
}

impl Shown {
    /// Refuses if there is a vault now that was not shown. Nothing else counts: whoever is removed
    /// could stop that by changing devices or files all the time.
    fn check(&self, now: &Self) -> Result<(), Error> {
        if now.vaults.iter().all(|vault| self.vaults.contains(vault)) {
            Ok(())
        } else {
            Err(Error::Changed(None))
        }
    }
}

impl Store {
    /// Changes a limit, or without a value gives it that of the spec again.
    pub(crate) fn set_limit(&mut self, named: &Named, value: Option<i64>) -> Result<(), Error> {
        self.change(|step| {
            match value {
                Some(value) => step.database.execute(
                    "INSERT OR REPLACE INTO limits (name, value) VALUES (?1, ?2)",
                    params![named.name, value],
                )?,
                None => step
                    .database
                    .execute("DELETE FROM limits WHERE name = ?1", [named.name])?,
            };
            Ok(())
        })
    }

    /// Everybody with their vaults and devices, as text.
    pub(crate) fn people(&mut self) -> Result<String, Error> {
        self.read(|step| {
            let mut lines = Vec::new();
            for (person, about) in step.all(
                &format!(
                    "SELECT people.id, format('person %d, since %s, %s', people.id,
                         date(people.added / 1000, 'unixepoch'), {KIB})
                     FROM people JOIN vaults ON vaults.person = people.id
                     LEFT JOIN files ON files.vault = vaults.id
                     GROUP BY people.id ORDER BY people.id"
                ),
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )? {
                lines.push(about);
                for (vault, size, apart) in step.all(
                    &format!(
                        "SELECT vaults.id, {KIB}, vaults.apart
                         FROM vaults LEFT JOIN files ON files.vault = vaults.id
                         WHERE vaults.person = ?1 GROUP BY vaults.id ORDER BY vaults.id"
                    ),
                    [person],
                    |row| {
                        Ok((
                            row.get::<_, VaultId>(0)?,
                            row.get::<_, String>(1)?,
                            row.get(2)?,
                        ))
                    },
                )? {
                    let apart = if apart { ", counts apart" } else { "" };
                    lines.push(format!("  vault {}, {size}{apart}", vault.text()));
                    lines.extend(step.devices_as_text(vault)?);
                }
            }
            Ok(lines.join("\n"))
        })
    }

    /// The vaults and files of a person, in a few words.
    pub(crate) fn about_person(&mut self, person: i64) -> Result<Shown, Error> {
        self.read(|step| step.about_person(person))
    }

    pub(crate) fn about_vault(&mut self, vault: VaultId) -> Result<Shown, Error> {
        self.read(|step| step.about_vault(vault))
    }

    /// Makes a code for a device of this vault, and with `end_all` first ends all access to it, if
    /// it is still the vault that was shown.
    /// Gives `None` if the vault had no file, so that it went with its last device.
    pub(crate) fn device_code(
        &mut self,
        vault: VaultId,
        device: Option<DeviceId>,
        end_all: Option<&Shown>,
    ) -> Result<Option<String>, Error> {
        let mut code = [0; 32];
        self.env.random(&mut code)?;
        let made = self.change(|step| {
            step.person_of(vault)?;
            if let Some(shown) = end_all {
                shown.check(&step.about_vault(vault)?)?;
                let devices = step.all(
                    "SELECT id, device, state FROM devices WHERE vault = ?1 AND state IN (0, 1)",
                    [vault],
                    device_to_end,
                )?;
                step.count_apart(vault, OWNER, None)?;
                step.end(vault, OWNER, devices)?;
                // Also those of the owner
                step.database.execute(
                    "UPDATE codes SET state = 2 WHERE vault = ?1 AND state = 0",
                    [vault],
                )?;
                if step.person_of(vault).is_err() {
                    return Ok(false);
                }
            }
            if let Some(device) = device {
                step.device_is_free(vault, device, true)?;
            }
            step.database.execute(
                "UPDATE codes SET state = 2
                 WHERE vault = ?1 AND made_by IS NULL AND device IS ?2 AND state = 0",
                params![vault, device],
            )?;
            step.database.execute(
                "INSERT INTO codes (hash, vault, device, ends, state) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Hash::of(&code),
                    vault,
                    device,
                    step.now.saturating_add(CODE),
                    UNUSED
                ],
            )?;
            Ok(true)
        })?;
        Ok(made.then(|| encode(&code)))
    }

    /// Lets a vault that counts apart count with the others of its person again. The owner
    /// answers for it, so nothing leads from it to its maker any more. `false` if it did already.
    pub(crate) fn count_together(&mut self, vault: VaultId) -> Result<bool, Error> {
        self.change(|step| {
            step.person_of(vault)?;
            let changed = step.database.execute(
                "UPDATE vaults SET apart = 0, made_by = NULL WHERE id = ?1 AND apart = 1",
                [vault],
            )?;
            Ok(changed == 1)
        })
    }

    /// Deletes a vault, if it is still the one that was shown.
    pub(crate) fn remove_vault(&mut self, vault: VaultId, shown: &Shown) -> Result<(), Error> {
        self.change(|step| {
            shown.check(&step.about_vault(vault)?)?;
            let person = step.person_of(vault)?;
            step.count_apart(vault, OWNER, None)?;
            step.forget_vault(vault, person)
        })
    }

    pub(crate) fn remove_person(&mut self, person: i64, shown: &Shown) -> Result<(), Error> {
        self.change(|step| {
            shown.check(&step.about_person(person)?)?;
            // Everything of a person goes with the row.
            step.database
                .execute("DELETE FROM people WHERE id = ?1", [person])?;
            Ok(())
        })
    }
}

impl Step<'_> {
    fn about_person(&self, person: i64) -> Result<Shown, Error> {
        self.shown(
            &format!(
                "SELECT format('person %d has %d vaults and %d files (%s)', people.id,
                     (SELECT count(*) FROM vaults WHERE person = people.id),
                     count(files.size), {KIB})
                 FROM people JOIN vaults ON vaults.person = people.id
                 LEFT JOIN files ON files.vault = vaults.id
                 WHERE people.id = ?1 GROUP BY people.id"
            ),
            "SELECT min(devices.id) FROM devices JOIN vaults ON vaults.id = devices.vault
             WHERE vaults.person = ?1 GROUP BY vaults.id ORDER BY 1",
            person,
        )
    }

    fn about_vault(&self, vault: VaultId) -> Result<Shown, Error> {
        self.shown(
            &format!(
                "SELECT format('this vault of person %d has %d devices with access and %d files (%s)',
                     vaults.person,
                     (SELECT count(*) FROM devices WHERE vault = vaults.id AND state = 0),
                     count(files.size), {KIB})
                 FROM vaults LEFT JOIN files ON files.vault = vaults.id
                 WHERE vaults.id = ?1 GROUP BY vaults.id"
            ),
            "SELECT min(id) FROM devices WHERE vault = ?1",
            vault,
        )
    }

    fn shown(&self, text: &str, vaults: &str, of: impl ToSql) -> Result<Shown, Error> {
        Ok(Shown {
            text: self
                .first(text, [&of], |row| row.get(0))?
                .ok_or(Error::NotFound)?,
            vaults: self.all(vaults, [&of], |row| row.get(0))?,
        })
    }

    fn person_of(&self, vault: VaultId) -> Result<i64, Error> {
        self.first("SELECT person FROM vaults WHERE id = ?1", [vault], |row| {
            row.get(0)
        })?
        .ok_or(Error::NotFound)
    }

    /// Those with access, and those that left a file.
    fn devices_as_text(&self, vault: VaultId) -> Result<Vec<String>, Error> {
        self.all(
            "SELECT devices.device, format('%s, added %s, last seen %s, %s',
                 iif(state = 0, 'has access', 'without access'),
                 date(added / 1000, 'unixepoch'),
                 strftime('%Y-%m-%d %H:%M', seen / 1000, 'unixepoch'),
                 iif(files.size IS NULL, 'no file', format('%,d KiB', (files.size + 1023) / 1024)))
             FROM devices LEFT JOIN files USING (vault, device)
             WHERE vault = ?1 AND (state = 0 OR state <> 3 AND files.size IS NOT NULL)
             ORDER BY state, added, devices.device",
            [vault],
            |row| {
                let (device, about): (DeviceId, String) = (row.get(0)?, row.get(1)?);
                Ok(format!("    device {}, {about}", device.text()))
            },
        )
    }
}
