-- What is known of the account and the feature gates while the backend is out
-- of reach. Tokens are never stored here.
CREATE TABLE gates_cache (
    feature    TEXT PRIMARY KEY,
    min_tier   TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);

CREATE TABLE account_cache (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    user_id      TEXT NOT NULL,
    email        TEXT NOT NULL,
    display_name TEXT,
    avatar_url   TEXT,
    tier         TEXT NOT NULL,
    refreshed_at INTEGER NOT NULL
);
