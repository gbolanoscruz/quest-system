-- Quest System V1 Core Schema

CREATE TABLE IF NOT EXISTS users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email VARCHAR(255) NOT NULL UNIQUE,
    display_name VARCHAR(120) NOT NULL,
    password_hash TEXT NOT NULL,
    timezone VARCHAR(64) NOT NULL DEFAULT 'America/Costa_Rica',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS quests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title VARCHAR(200) NOT NULL,
    description TEXT,
    quest_type VARCHAR(20) NOT NULL DEFAULT 'MAIN'
        CHECK (quest_type IN ('MAIN', 'SIDE', 'DAILY')),
    status VARCHAR(20) NOT NULL DEFAULT 'ACTIVE'
        CHECK (status IN ('ACTIVE', 'COMPLETED', 'ARCHIVED', 'DRAFT_AI')),
    priority SMALLINT NOT NULL DEFAULT 2
        CHECK (priority BETWEEN 1 AND 4),
    estimated_minutes INTEGER CHECK (estimated_minutes IS NULL OR estimated_minutes > 0),
    start_at TIMESTAMPTZ,
    due_at TIMESTAMPTZ,
    rrule TEXT,
    completed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_quests_user_status ON quests(user_id, status);
CREATE INDEX IF NOT EXISTS idx_quests_due_at ON quests(due_at) WHERE due_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS sub_quests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    quest_id UUID NOT NULL REFERENCES quests(id) ON DELETE CASCADE,
    title VARCHAR(200) NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    is_sequential BOOLEAN NOT NULL DEFAULT FALSE,
    is_completed BOOLEAN NOT NULL DEFAULT FALSE,
    completed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_sub_quests_quest_pos ON sub_quests(quest_id, position);

CREATE TABLE IF NOT EXISTS related_entities (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name VARCHAR(120) NOT NULL,
    entity_type VARCHAR(30) NOT NULL
        CHECK (entity_type IN ('PERSON', 'PET', 'PLACE', 'ITEM', 'OTHER')),
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (user_id, name, entity_type)
);

CREATE TABLE IF NOT EXISTS quest_entities (
    quest_id UUID NOT NULL REFERENCES quests(id) ON DELETE CASCADE,
    entity_id UUID NOT NULL REFERENCES related_entities(id) ON DELETE CASCADE,
    PRIMARY KEY (quest_id, entity_id)
);

-- Tracks completion history for recurring quests and adaptive prioritization
CREATE TABLE IF NOT EXISTS quest_completions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    quest_id UUID NOT NULL REFERENCES quests(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    completed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    actual_minutes INTEGER CHECK (actual_minutes IS NULL OR actual_minutes > 0)
);

CREATE INDEX IF NOT EXISTS idx_quest_completions_user_time
    ON quest_completions(user_id, completed_at DESC);