-- SPDX-License-Identifier: AGPL-3.0-only
-- Masjiduna database design: projections
--
-- A projection is derived from the tables of adapters/sqlite/migrations/ and can be rebuilt from them at any time.
-- It lives in its own database file (search.db), not in the main database, so the migrator and
-- its additive-only gate never see it: a projection may be dropped and built again.
-- No command decides anything from a projection (rewrite spec section 9).

-- Public search index. rowid is directory_mosque.id. It holds no contact data.
-- name and address hold the main text and every translation, so a search works in any language.
-- The tokenizer option keeps combining marks inside a word (Bangla, Hindi, Arabic and others).
-- The default tokenizer splits such words. Languages written without spaces (Chinese, Japanese,
-- Thai) need the trigram tokenizer: rebuild this projection with tokenize = 'trigram' for them.
CREATE VIRTUAL TABLE search_mosque_fts USING fts5 (
  name,
  address,
  area,
  facilities,
  tokenize = "unicode61 categories 'L* N* Co Mn Mc'"
);
