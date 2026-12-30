-- v0.2 安全与同步可靠性迁移
-- 1) 删除旧版不安全的 local_key_seed（密钥现由 AndroidKeyStore / Windows DPAPI 外部管理）
DELETE FROM meta WHERE key = 'local_key_seed';

-- 2) 重建 session_cookies，完整保留 path / host_only / secure / http_only / same_site 属性
DROP TABLE IF EXISTS session_cookies;
CREATE TABLE session_cookies (
    domain TEXT NOT NULL,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    ciphertext TEXT NOT NULL,
    secure INTEGER NOT NULL DEFAULT 0,
    http_only INTEGER NOT NULL DEFAULT 0,
    host_only INTEGER NOT NULL DEFAULT 1,
    same_site TEXT NOT NULL DEFAULT 'unspecified',
    expires_at INTEGER,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (domain, path, name)
);

-- 3) 模块级同步状态追踪
CREATE TABLE IF NOT EXISTS module_sync_state (
    module TEXT PRIMARY KEY,
    synced_at INTEGER NOT NULL,
    status TEXT NOT NULL,
    error_msg TEXT NOT NULL DEFAULT ''
);
