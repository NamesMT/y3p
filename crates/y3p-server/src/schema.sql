-- What the owner changed: `config.rs` has the names.
CREATE TABLE limits (
  name TEXT PRIMARY KEY,
  value INTEGER NOT NULL
) STRICT;

CREATE TABLE people (
  -- Never used again: the owner removes a person by it.
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  added INTEGER NOT NULL
) STRICT;

CREATE TABLE vaults (
  id BLOB PRIMARY KEY,
  person INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  -- Random, and another one after every change of the devices or files
  cursor BLOB NOT NULL,
  -- The device of another vault that made this one, if an invite did not
  made_by INTEGER REFERENCES devices ON DELETE SET NULL,
  -- 1 if that device, or one before it in the chain, was removed: it counts apart
  apart INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX vaults_of_a_person ON vaults (person);
CREATE INDEX vaults_by_maker ON vaults (made_by);

CREATE TABLE devices (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  vault BLOB NOT NULL REFERENCES vaults ON DELETE CASCADE,
  device BLOB NOT NULL,
  -- 0: has access. 1: ended its own access, or stored no file in its first day. 2: was removed.
  -- 3: from before it came back. It is kept: it is the link to the devices that it added, and to the codes
  -- that it made and used
  state INTEGER NOT NULL,
  added_by INTEGER REFERENCES devices ON DELETE SET NULL,
  added INTEGER NOT NULL,
  seen INTEGER NOT NULL,
  -- 1 if it ever stored a file
  stored INTEGER NOT NULL
) STRICT;

CREATE UNIQUE INDEX devices_by_name ON devices (vault, device) WHERE state <> 3;
CREATE INDEX devices_by_adder ON devices (added_by);
CREATE INDEX devices_without_file ON devices (added) WHERE state = 0 AND stored = 0;

-- Every token that was ever used, as SHA-256. Only one with a device gives access.
CREATE TABLE tokens (
  hash BLOB PRIMARY KEY,
  device INTEGER REFERENCES devices ON DELETE SET NULL
) STRICT;

CREATE INDEX tokens_of_a_device ON tokens (device);

CREATE TABLE codes (
  -- SHA-256
  hash BLOB PRIMARY KEY,
  -- None in an invite
  vault BLOB REFERENCES vaults ON DELETE CASCADE,
  -- The only device that can use it, if there is one
  device BLOB,
  -- None for a code of the owner of the server
  made_by INTEGER REFERENCES devices ON DELETE CASCADE,
  ends INTEGER NOT NULL,
  -- 0: unused. 1: used. 2: ended before its time
  state INTEGER NOT NULL,
  -- The device that used it
  used_by INTEGER REFERENCES devices ON DELETE CASCADE
) STRICT;

CREATE INDEX codes_of_a_vault ON codes (vault);
CREATE INDEX codes_that_work ON codes (vault) WHERE state = 0;
CREATE INDEX codes_of_a_device ON codes (made_by);
CREATE INDEX codes_by_user ON codes (used_by);
CREATE INDEX codes_not_used ON codes (ends) WHERE state <> 1;

CREATE TABLE files (
  vault BLOB NOT NULL REFERENCES vaults ON DELETE CASCADE,
  device BLOB NOT NULL,
  size INTEGER NOT NULL,
  time INTEGER NOT NULL,
  -- SHA-256
  hash BLOB NOT NULL,
  -- The last column, so that a list does not read it
  data BLOB NOT NULL,
  PRIMARY KEY (vault, device)
) STRICT;
