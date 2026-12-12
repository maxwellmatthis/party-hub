-- Remove plaintext author secrets after the 0.8.x application has hashed and cleared them.
CREATE TEMP TABLE author_secret_drop_guard (
    plaintext_secret TEXT NOT NULL CHECK (plaintext_secret = '')
);

INSERT INTO author_secret_drop_guard (plaintext_secret)
SELECT author_secret FROM authors
WHERE author_secret IS NOT NULL AND author_secret <> '';

DROP TABLE author_secret_drop_guard;

ALTER TABLE authors DROP COLUMN author_secret;
