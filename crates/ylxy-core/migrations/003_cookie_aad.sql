-- v0.3 AES-256-GCM per-row AAD binding for session_cookies
-- Legacy rows keep aad_version = 0 until transparently upgraded to aad_version = 1 on load.
-- Rows already at aad_version = 1 are verified strictly against (domain, path, name) AAD.
ALTER TABLE session_cookies ADD COLUMN aad_version INTEGER NOT NULL DEFAULT 0;
