-- Refresh-token rotation and reuse detection.
-- Each refresh token is single-use: using it rotates the session and marks
-- the old jti as revoked with reason 'rotated'. Replaying a rotated token
-- revokes every active session for that user (reason 'reuse_detected').
ALTER TABLE user_sessions ADD COLUMN rotated_at TIMESTAMPTZ;
ALTER TABLE user_sessions ADD COLUMN replaced_by UUID REFERENCES user_sessions(id) ON DELETE SET NULL;
ALTER TABLE user_sessions ADD COLUMN revoked_reason TEXT NOT NULL DEFAULT '';

CREATE INDEX idx_user_sessions_user ON user_sessions(user_id);
CREATE INDEX idx_user_sessions_active ON user_sessions(user_id) WHERE revoked_at IS NULL;
