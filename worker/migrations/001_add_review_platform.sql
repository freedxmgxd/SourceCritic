-- One-time migration: add optional platform/port key to user_reviews
-- Apply remotely with:
--   wrangler d1 execute sourcecritic-community --remote --file=migrations/001_add_review_platform.sql

ALTER TABLE user_reviews ADD COLUMN platform TEXT;
