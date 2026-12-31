ALTER TABLE "members" ADD COLUMN "entra_oid" TEXT;
CREATE UNIQUE INDEX "index_members_by_entra_oid" ON "members" ("entra_oid");
CREATE TABLE "sessions" (
    "token_hash" TEXT NOT NULL,
    "member_id" BIGINT NOT NULL,
    "expires_at" TIMESTAMPTZ(6) NOT NULL,
    PRIMARY KEY ("token_hash")
);
CREATE INDEX "index_sessions_by_member_id" ON "sessions" ("member_id");
-- Written by hand: Toasty does not generate foreign keys. Deleting a member signs them out.
ALTER TABLE "sessions" ADD FOREIGN KEY ("member_id") REFERENCES "members" ("id") ON DELETE CASCADE;
