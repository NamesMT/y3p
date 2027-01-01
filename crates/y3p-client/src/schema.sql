-- Everything that a device saves of a vault. `file` is encrypted, and `secret` is the secret key.
-- `revision` goes up with each save, so that whoever has the vault open sees that it is old.
CREATE TABLE vault (
  id BLOB PRIMARY KEY NOT NULL,
  device BLOB NOT NULL,
  secret BLOB NOT NULL,
  revision INTEGER NOT NULL,
  file BLOB NOT NULL,
  mark_file BLOB NOT NULL,
  mark INTEGER NOT NULL,
  removed INTEGER NOT NULL,
  finished_digest BLOB,
  finished_at INTEGER,
  finished_repeats INTEGER
) STRICT;

-- What is in a form that is not saved, sealed for this vault and device id. A device can take another id.
CREATE TABLE draft (
  vault BLOB NOT NULL REFERENCES vault (id) ON DELETE CASCADE,
  id BLOB NOT NULL,
  device BLOB NOT NULL,
  sealed BLOB NOT NULL,
  PRIMARY KEY (vault, id)
) STRICT;
