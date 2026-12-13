-- Notes on the app itself, jotted while using it, for an agent to work through later.
-- A note is deleted once it has been dealt with, so it is never edited and has no updated_at.
CREATE TABLE feedback (
    id           UUID DEFAULT uuidv7() CONSTRAINT pk_feedback PRIMARY KEY,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    household_id UUID NOT NULL CONSTRAINT fk_feedback_household REFERENCES household(id) ON DELETE CASCADE,
    note         TEXT NOT NULL CONSTRAINT chk_feedback_note CHECK (btrim(note) <> '')
);
