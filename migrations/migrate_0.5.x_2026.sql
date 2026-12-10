-- Add hashed author secrets and optional per-guest email language.
ALTER TABLE authors ADD COLUMN author_secret_hash TEXT;
ALTER TABLE guests ADD COLUMN language TEXT;
