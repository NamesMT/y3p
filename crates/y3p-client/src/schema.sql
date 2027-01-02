-- Everything that a device saves of a vault. `file` is encrypted, and `secret` is the secret key.
-- `revision` goes up with each save, so that whoever has the vault open sees that it is old.
CREATE TABLE vault (
  id BLOB PRIMARY KEY NOT NULL,
  device BLOB NOT NULL,
  secret BLOB NOT NULL,
  revision INTEGER NOT NULL,
  saved_at INTEGER NOT NULL,
  -- The fingerprint of `file`
  digest BLOB NOT NULL,
  file BLOB NOT NULL,
  mark_file BLOB NOT NULL,
  mark INTEGER NOT NULL,
  removed INTEGER NOT NULL,
  finished_digest BLOB,
  finished_at INTEGER,
  finished_repeats INTEGER,
  -- The id of the recovery kit that the user says they have
  saved_kit TEXT,
  -- The last backup, the kit that opens it, and what was in it: sealed, and NULL if nobody knows
  -- whether that file is still whole
  backup_at INTEGER,
  backup_kit TEXT,
  backup_mark BLOB,
  -- The revision with which the last one began
  backup_begun INTEGER,
  -- Another device set a new password or kit. These earlier copies open with the old ones, and stay until
  -- the user has shown the new one or set another.
  old_password INTEGER,
  old_kit INTEGER
) STRICT;

-- Where else a vault is kept, and what this device knows of that place: `SyncState`, as JSON. The
-- logins in it are sealed for this vault and device id.
CREATE TABLE sync (
  vault BLOB PRIMARY KEY NOT NULL REFERENCES vault (id) ON DELETE CASCADE,
  state TEXT NOT NULL
) STRICT;

-- What is in a form that is not saved, sealed for this vault and device id. A device can take another id.
CREATE TABLE draft (
  vault BLOB NOT NULL REFERENCES vault (id) ON DELETE CASCADE,
  id BLOB NOT NULL,
  device BLOB NOT NULL,
  sealed BLOB NOT NULL,
  PRIMARY KEY (vault, id)
) STRICT;

-- Earlier files of a vault, in the order in which they were replaced. Only to compare them with it.
CREATE TABLE copy (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  vault BLOB NOT NULL REFERENCES vault (id) ON DELETE CASCADE,
  saved_at INTEGER NOT NULL,
  -- Two states were found, and this is the one that was not taken.
  is_damage INTEGER NOT NULL,
  file BLOB NOT NULL
) STRICT;

CREATE INDEX copy_vault ON copy (vault);

-- The fingerprint of each state that the second copy can have: see `second.rs`.
CREATE TABLE sent (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  vault BLOB NOT NULL REFERENCES vault (id) ON DELETE CASCADE,
  digest BLOB NOT NULL
) STRICT;

CREATE INDEX sent_vault ON sent (vault);
