-- Everything that a device saves of a vault. `file` is encrypted, and `secret` is the secret key.
-- `revision` goes up with each save, so that whoever has the vault open sees that it is old.
CREATE TABLE vault (
  id BLOB PRIMARY KEY NOT NULL,
  -- For "Vault 01", as long as the name is not known. No other one ever gets it.
  number INTEGER NOT NULL UNIQUE,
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
  -- The name, if the user wants to see it while the vault is locked
  shown_name TEXT,
  -- How many wrong passwords were typed in a row
  tries INTEGER NOT NULL DEFAULT 0,
  -- When the master password was typed last
  typed_at INTEGER NOT NULL DEFAULT 0,
  -- The keys, sealed for a fingerprint: see `fingerprint.rs`
  finger_secret BLOB,
  finger_key BLOB,
  finger_lock BLOB,
  -- The user removed the vault, and can still put it back.
  removed_at INTEGER,
  -- The earlier copies that the password or the kit from before still opens, until the user has shown the
  -- new one: see `access.rs`. They stay as they are.
  old_password INTEGER,
  old_kit INTEGER,
  -- The names of the devices that count again after a backup, sealed, until the user has read them
  came_back BLOB
) STRICT;

-- The last number that a vault got, also if that one is gone.
CREATE TABLE numbers (last INTEGER NOT NULL) STRICT;
INSERT INTO numbers VALUES (0);

-- What the user has chosen for this device, as the app writes it. Nothing here is secret.
CREATE TABLE setting (
  name TEXT PRIMARY KEY NOT NULL,
  value TEXT NOT NULL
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
  saved_at INTEGER NOT NULL,
  sealed BLOB NOT NULL,
  PRIMARY KEY (vault, id)
) STRICT;

-- What the user still has to hear: see `Notes`. It goes once they have read it.
CREATE TABLE note (
  what TEXT PRIMARY KEY NOT NULL,
  number INTEGER NOT NULL
) STRICT;

-- Earlier files of a vault, in the order in which they were replaced. Only to compare them with it.
CREATE TABLE copy (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  vault BLOB NOT NULL REFERENCES vault (id) ON DELETE CASCADE,
  saved_at INTEGER NOT NULL,
  -- When it was replaced
  kept_at INTEGER NOT NULL,
  -- `Before` in `copies.rs`, or NULL for an ordinary save
  before TEXT,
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
