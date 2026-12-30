ALTER TABLE "time_entries" ADD COLUMN "request_key" TEXT;
CREATE UNIQUE INDEX "index_time_entries_by_request_key" ON "time_entries" ("request_key");
