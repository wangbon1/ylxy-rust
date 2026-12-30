-- v0.3 AES-256-GCM per-row AAD binding for session_cookies
-- Legacy rows at aad_version = 0 (no AAD) or aad_version = 1 ((domain, path, name) AAD)
-- are transparently upgraded on load to aad_version = 2 (full security-attribute AAD).
-- Rows already at aad_version = 2 are verified strictly against full-attribute AAD without fallback.
ALTER TABLE session_cookies ADD COLUMN aad_version INTEGER NOT NULL DEFAULT 0;
