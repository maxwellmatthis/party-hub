-- Add invitation theme settings for the 0.5.0 release.
ALTER TABLE parties ADD COLUMN theme TEXT NOT NULL
    DEFAULT '{"kind":"colorwash","color_a":"#667eea","color_b":"#764ba2"}';
